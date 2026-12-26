use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, SymbolId};
use oxc::span::{GetSpan, Span};

use crate::syntax::Script;

/// A read of one element by a literal index: `variable[3]`.
pub struct IndexedRead<'a> {
    pub node: NodeId,
    pub member: &'a ComputedMemberExpression<'a>,
    pub index: usize,
}

/// Every read of the variable, or nothing when some reference is not a plain indexed read.
pub fn reads<'a>(script: &Script<'a>, variable: SymbolId) -> Option<Vec<IndexedRead<'a>>> {
    let nodes = script.semantic.nodes();
    script
        .semantic
        .scoping()
        .get_resolved_references(variable)
        .filter(|reference| reference.is_read())
        .map(|reference| read(script, nodes.parent_id(reference.node_id())))
        .collect()
}

/// The indexed read the node is, if it is one.
pub fn read<'a>(script: &Script<'a>, node: NodeId) -> Option<IndexedRead<'a>> {
    let nodes = script.semantic.nodes();
    let AstKind::ComputedMemberExpression(member) = nodes.kind(node) else {
        return None;
    };
    let Expression::NumericLiteral(index) = &member.expression else {
        return None;
    };

    let is_written = match nodes.parent_kind(node) {
        AstKind::AssignmentExpression(assignment) => assignment.left.span() == member.span,
        AstKind::UpdateExpression(_) => true,
        AstKind::UnaryExpression(unary) => unary.operator == UnaryOperator::Delete,
        _ => false,
    };

    (!is_written).then_some(IndexedRead {
        node,
        member,
        index: index.value as usize,
    })
}

/// The replacement for `replaced`, followed by a space where a word comes directly after it, as in
/// `values[1]in other`: the closing bracket no longer keeps the two apart.
pub fn spaced(script: &Script, replaced: Span, text: &str) -> String {
    let rest = &script.source[replaced.end as usize..];
    let separator = if rest.starts_with(|next: char| next.is_ascii_alphanumeric()) {
        " "
    } else {
        ""
    };

    format!("{text}{separator}")
}
