//! Handler-only state: outer variables that only the handlers and the load-time setup touch.

use std::collections::HashMap;

use oxc::ast::AstKind;
use oxc::ast::ast::ArrayExpression;
use oxc::semantic::{NodeId, Reference, SymbolId};
use oxc::span::GetSpan;

use super::Role;
use crate::extract::names;
use crate::extract::pools::bootstrap;
use crate::syntax::Script;

/// Each such variable with the name handler source gives it, numbered in declaration order.
pub fn of(
    script: &Script,
    handlers: &ArrayExpression,
    roles: &HashMap<SymbolId, Role>,
) -> HashMap<SymbolId, String> {
    let scoping = script.semantic.scoping();

    let mut state: Vec<SymbolId> = scoping
        .symbol_ids()
        .filter(|symbol| !roles.contains_key(symbol))
        .filter(|symbol| is_touched_only_by_handlers(script, handlers, *symbol))
        .filter(|symbol| holds_a_primitive(script, *symbol))
        .collect();
    state.sort_by_key(|symbol| scoping.symbol_span(*symbol).start);

    state
        .into_iter()
        .enumerate()
        .map(|(index, symbol)| (symbol, names::state(index)))
        .collect()
}

/// Declared outside the handler table, used inside it, and otherwise only by code that
/// runs once, at load time, before the table exists.
fn is_touched_only_by_handlers(
    script: &Script,
    handlers: &ArrayExpression,
    symbol: SymbolId,
) -> bool {
    let semantic = &script.semantic;
    let scoping = semantic.scoping();
    let table = handlers.span;

    let is_declared_outside = !table.contains_inclusive(scoping.symbol_span(symbol));
    let (inside, outside): (Vec<&Reference>, Vec<&Reference>) = scoping
        .get_resolved_references(symbol)
        .partition(|reference| table.contains_inclusive(semantic.reference_span(reference)));

    let is_setup = |reference: &&Reference| {
        let precedes_table = semantic.reference_span(reference).end <= table.start;
        precedes_table && runs_at_load(script, symbol, reference.node_id())
    };
    is_declared_outside && !inside.is_empty() && outside.iter().all(is_setup)
}

/// Whether every function between the node and the variable's own scope is called where it is written.
fn runs_at_load(script: &Script, symbol: SymbolId, node: NodeId) -> bool {
    let home = script.semantic.scoping().symbol_scope_id(symbol);
    let mut ancestors = script.semantic.nodes().ancestor_kinds(node).peekable();

    while let Some(kind) = ancestors.next() {
        let (scope, span) = match kind {
            AstKind::Function(function) => (function.scope_id(), function.span),
            AstKind::ArrowFunctionExpression(arrow) => (arrow.scope_id(), arrow.span),
            _ => continue,
        };
        if scope == home {
            return true;
        }

        let is_called_in_place = match ancestors.peek() {
            Some(AstKind::CallExpression(call)) => call.callee.span() == span,
            _ => false,
        };
        if !is_called_in_place {
            return false;
        }
    }

    true
}

fn holds_a_primitive(script: &Script, symbol: SymbolId) -> bool {
    let scope = script.semantic.scoping().symbol_scope_id(symbol);
    let values = bootstrap::evaluate(script, scope, script.program.span.end);
    values.contains_key(&symbol)
}
