//! Calls a function by its own name where the program only ever calls it through one variable.
//!
//! The bundle keeps its functions in shared variables: `v756_3 = fn_000040;` once, then
//! `v756_3(x)` everywhere. When the variable is written that one time and only ever called,
//! each call can name the function, and the variable goes.
//!
//! One difference remains: a call made before the assignment ran used to fail, and now works.

use crate::syntax::{Edits, Script};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, Reference, SymbolId};
use oxc::span::{GetSpan, Span};

use super::assignments::statement_assigning_to;
use super::is_within_scope;

pub fn call_functions_by_name(script: &Script) -> Edits {
    let scoping = script.semantic.scoping();

    let mut edits = Edits::default();
    for alias in scoping
        .symbol_ids()
        .filter_map(|variable| Alias::of(script, variable))
    {
        for call in alias.calls {
            edits.replace(call, scoping.symbol_name(alias.function));
        }
        edits.delete(alias.assignment);
    }
    edits
}

/// A variable that stands for one function.
struct Alias {
    function: SymbolId,
    /// The statement `variable = function;`.
    assignment: Span,
    /// Where the variable is named as the thing to call.
    calls: Vec<Span>,
}

impl Alias {
    fn of(script: &Script, variable: SymbolId) -> Option<Self> {
        if !script.is_assigned_once(variable) {
            return None;
        }

        let semantic = &script.semantic;
        let (writes, reads): (Vec<&Reference>, Vec<&Reference>) = semantic
            .scoping()
            .get_resolved_references(variable)
            .partition(|reference| reference.is_write());
        let (assignment, value) = statement_assigning_to(script, writes.first()?.node_id())?;
        let function = declared_function(script, value)?;

        let function_scope = semantic.scoping().symbol_scope_id(function);
        let can_name_function = |read: &&Reference| {
            is_within_scope(script, read.scope_id(), function_scope)
                && is_called(script, read.node_id())
        };

        reads.iter().all(can_name_function).then(|| Self {
            function,
            assignment,
            calls: reads
                .iter()
                .map(|read| semantic.reference_span(read))
                .collect(),
        })
    }
}

/// The function a name always stands for, when a declaration makes it.
fn declared_function(script: &Script, value: &Expression) -> Option<SymbolId> {
    let Expression::Identifier(name) = value else {
        return None;
    };
    let function = script.symbol(name)?;
    let is_declared = matches!(
        script.semantic.symbol_declaration(function).kind(),
        AstKind::Function(function) if function.is_declaration()
    );
    (is_declared && !script.is_reassigned(function)).then_some(function)
}

/// Whether the reference is what a call or a `new` invokes.
fn is_called(script: &Script, reference: NodeId) -> bool {
    let nodes = script.semantic.nodes();
    let callee = match nodes.parent_kind(reference) {
        AstKind::CallExpression(call) => &call.callee,
        AstKind::NewExpression(new) => &new.callee,
        _ => return false,
    };
    callee.span() == nodes.kind(reference).span()
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::call_functions_by_name;

    #[test]
    fn calls_the_function_a_variable_only_stands_for() {
        let program = "function f() { var v1; function g() {} function h() { return v1(2); } v1 = g; return v1(1) + h(); }";
        let expected = "function f() { var v1; function g() {} function h() { return g(2); }  return g(1) + h(); }";
        assert_eq!(once(program, call_functions_by_name), expected);
    }

    #[test]
    fn keeps_a_variable_that_is_passed_on_reassigned_or_out_of_reach() {
        let passed = "function f() { var v1; function g() {} v1 = g; return k(v1); }";
        assert_eq!(once(passed, call_functions_by_name), passed);

        let reassigned = "function f() { var v1; function g() {} v1 = g; v1 = null; return v1(); }";
        assert_eq!(once(reassigned, call_functions_by_name), reassigned);

        let out_of_reach =
            "function f() { var v1; function h() { function g() {} v1 = g; } h(); return v1(); }";
        assert_eq!(once(out_of_reach, call_functions_by_name), out_of_reach);
    }
}
