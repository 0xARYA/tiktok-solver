use std::collections::BTreeSet;

use crate::disassemble::{Disassembly, function_label};
use crate::lift::{Machine, Mnemonic, Operation, registers};

use crate::decompile::fold::fold;
use crate::decompile::functions::{Function, Functions};
use crate::decompile::graph::cfg::Cfg;
use crate::decompile::graph::tries::Tries;
use crate::decompile::graph::webs::split_registers;
use crate::decompile::ir::CAUGHT;
use crate::decompile::native;
use crate::decompile::print::{Printer, Registers};
use crate::decompile::scope::Scope;
use crate::decompile::structure::structure;
use crate::decompile::tidy::{caught_stays_in_handlers, tidy};
use crate::decompile::translate::Arguments;
use crate::error::{Error, Result};

const TANGLED_REGIONS: &str = "protected regions do not nest cleanly";
const IRREDUCIBLE: &str = "control flow cannot be written with loops, conditionals and try blocks";

pub struct Pipeline<'a> {
    pub machine: &'a Machine,
    pub disassembly: &'a Disassembly,
    pub functions: &'a Functions,
}

impl Pipeline<'_> {
    /// The function and, nested inside it, every function it creates.
    pub fn function(&self, function: &Function) -> Result<String> {
        let scope = Scope {
            functions: self.functions,
            function,
        };
        let body = match self.sole_native(function) {
            Some(source) => self.native_body(source, scope)?,
            None => self.bytecode_body(scope)?,
        };

        let name = function_label(function.entry);
        Ok(format!("function {name}() {{\n{body}\n}}"))
    }

    /// The handler source, when the function is one instruction that runs a native handler.
    fn sole_native(&self, function: &Function) -> Option<&str> {
        let [address] = function.instructions.as_slice() else {
            return None;
        };
        let [operation] = self.operations(*address) else {
            return None;
        };

        if operation.mnemonic != Mnemonic::Native {
            return None;
        }
        operation.source()
    }

    /// A native handler's own code, with its registers as variables.
    fn native_body(&self, source: &str, scope: Scope) -> Result<String> {
        let function = scope.function;
        let captured = self.names_inner_functions_expect(function);
        let native = native::rewrite(source, scope, &captured)
            .map_err(|reason| unsupported(function, &reason))?;

        let mut parts = vec![format!("var {};", native.declarations().join(", "))];
        parts.extend(self.children(function)?);
        parts.push(native.body.trim_end().to_string());
        parts.push(format!("return r{};", registers::RETURN));
        Ok(parts.join("\n"))
    }

    /// Names that code kept verbatim in any function nested inside `function`, at any depth,
    /// expects to find outside itself.
    fn names_inner_functions_expect(&self, function: &Function) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for child in &function.children {
            let child = self.functions.get(*child);
            for address in &child.instructions {
                let sources = self
                    .operations(*address)
                    .iter()
                    .filter_map(Operation::source);
                names.extend(sources.flat_map(native::free_names));
            }
            names.extend(self.names_inner_functions_expect(child));
        }
        names
    }

    /// A bytecode function with its loops, conditionals and `try` blocks rebuilt, stage by stage.
    fn bytecode_body(&self, scope: Scope) -> Result<String> {
        let function = scope.function;
        let arguments = Arguments {
            machine: self.machine,
            scope,
            boxes: Default::default(),
        };
        let mut cfg = Cfg::build(&arguments, self.disassembly)?;
        let tries = Tries::of(&cfg).ok_or_else(|| unsupported(function, TANGLED_REGIONS))?;
        fold(&mut cfg, &tries);
        split_registers(&mut cfg, &tries);

        let structured =
            structure(&cfg, &tries).ok_or_else(|| unsupported(function, IRREDUCIBLE))?;
        let nodes = tidy(structured.nodes);

        let registers = Registers::of(&cfg);
        let catch_parameter = caught_stays_in_handlers(&nodes);
        let printer = Printer {
            registers: &registers,
            repeated_closures: &cfg.closures_made_in_cycles(&tries),
            catch_parameter,
        };
        let code = printer.nodes(&nodes);

        let mut variables = registers.declarations();
        variables.extend(arguments.boxes.into_inner());
        if tries.any_catch() && !catch_parameter {
            variables.push(CAUGHT.to_string());
        }

        let mut parts = notes(&tries, &structured.finally_inside_try);
        if !variables.is_empty() {
            parts.push(format!("var {};", variables.join(", ")));
        }
        parts.extend(self.children(function)?);
        parts.push(code);
        Ok(parts.join("\n"))
    }

    fn children(&self, function: &Function) -> Result<Vec<String>> {
        function
            .children
            .iter()
            .map(|child| self.function(self.functions.get(*child)))
            .collect()
    }

    fn operations(&self, address: u32) -> &[Operation] {
        self.disassembly.instructions[&address].operations(self.machine)
    }
}

fn unsupported(function: &Function, reason: &str) -> Error {
    Error::Code {
        address: function.entry,
        reason: reason.to_string(),
    }
}

/// Comments on where the rebuilt code follows JavaScript and the dispatcher does something else.
fn notes(tries: &Tries, finally_inside_try: &[u32]) -> Vec<String> {
    let unclosed = tries.unclosed.iter().map(|address| {
        format!("// At {address:06x} the bytecode jumps out of a try without leaving it, so the dispatcher keeps the handler installed. This code leaves the try.")
    });
    let rethrown = finally_inside_try.iter().map(|address| {
        format!("// When the try/finally opened at {address:06x} throws, the dispatcher runs the finalizer and returns an internal value. This code rethrows to the enclosing catch.")
    });
    unclosed.chain(rethrown).collect()
}
