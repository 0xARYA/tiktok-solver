//! Turns a disassembled virtual machine program back into JavaScript.
//!
//! Each function goes through these stages, which `pipeline` runs in order:
//!
//! 1. `translate`: instructions to statements over registers
//! 2. `graph`: basic blocks, protected regions, and which values share a register by chance
//! 3. `fold`: temporaries into the expressions that read them, within a block
//! 4. `structure`: blocks to loops, conditionals and `try`
//! 5. `tidy`: what only shows once the code is structured
//! 6. `print`: JavaScript text
//!
//! `native` does the same for functions the bundle keeps as JavaScript. Then `rewrite` works on the text
//! of the whole program.

mod fold;
mod functions;
mod graph;
mod ir;
mod native;
mod pipeline;
mod print;
mod rewrite;
mod runtime;
mod scope;
mod structure;
mod tidy;
mod translate;

use crate::disassemble::Disassembly;
use crate::error::Result;
use crate::lift::Machine;

use functions::Functions;
use pipeline::Pipeline;

/// The program as nested JavaScript functions, preceded by the helpers they call.
pub fn decompile(machine: &Machine, disassembly: &Disassembly) -> Result<String> {
    let functions = Functions::build(machine, disassembly)?;
    let pipeline = Pipeline {
        machine,
        disassembly,
        functions: &functions,
    };
    let root = pipeline.function(functions.get(functions.root))?;

    rewrite::write_out(&format!("{}\n\n{root}\n", runtime::HELPERS))
}
