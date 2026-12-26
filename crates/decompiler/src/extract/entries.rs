use oxc::ast::AstKind;
use oxc::ast::ast::*;

use crate::error::{Error, Result};
use crate::extract::image::Entry;
use crate::extract::locate::Layout;
use crate::syntax::Script;

pub fn dispatcher_calls<'a>(script: &Script<'a>, layout: &Layout) -> Vec<&'a CallExpression<'a>> {
    let nodes = script.semantic.nodes();
    script
        .semantic
        .scoping()
        .get_resolved_references(layout.dispatcher_symbol)
        .filter_map(|reference| match nodes.parent_kind(reference.node_id()) {
            AstKind::CallExpression(call) => Some(call),
            _ => None,
        })
        .collect()
}

/// The entry points that dispatcher calls name literally.
pub fn fixed(dispatcher_calls: &[&CallExpression]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = dispatcher_calls
        .iter()
        .filter_map(|call| literal(call))
        .collect();
    entries.sort();
    entries.dedup();

    entries
}

/// The entry point of the one dispatcher call made without a parent frame.
pub fn start(dispatcher_calls: &[&CallExpression]) -> Result<Entry> {
    let call = dispatcher_calls
        .iter()
        .find(|call| has_no_parent(call))
        .ok_or(Error::NotFound("the call that starts the virtual machine"))?;

    literal(call).ok_or(Error::NotFound(
        "a literal entry point in the starting call",
    ))
}

/// `dispatcher(<ip>, parent, this, arguments, 0, <boundary>)` with both numbers literal.
fn literal(call: &CallExpression) -> Option<Entry> {
    match (call.arguments.first()?, call.arguments.get(5)?) {
        (Argument::NumericLiteral(ip), Argument::NumericLiteral(boundary)) => Some(Entry {
            ip: ip.value as u32,
            boundary: boundary.value as u32,
        }),
        _ => None,
    }
}

/// `dispatcher(<ip>, void 0, ...)`
fn has_no_parent(call: &CallExpression) -> bool {
    match call.arguments.get(1) {
        Some(Argument::UnaryExpression(parent)) => parent.operator == UnaryOperator::Void,
        _ => false,
    }
}
