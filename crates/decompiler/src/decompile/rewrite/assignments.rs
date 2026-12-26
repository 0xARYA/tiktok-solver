//! Plain assignments to a variable, `x = value`, which most passes look for.

use crate::syntax::Script;
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, SymbolId};
use oxc::span::{GetSpan, Span};

/// The variable and the value of `variable = value`.
pub(super) fn plain_assignment<'e, 'a>(
    script: &Script,
    assignment: &'e AssignmentExpression<'a>,
) -> Option<(SymbolId, &'e Expression<'a>)> {
    let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left else {
        return None;
    };
    if !assignment.operator.is_assign() {
        return None;
    }
    Some((script.symbol(target)?, &assignment.right))
}

/// The value of `variable = value`, for the reference that names `variable` there.
pub(super) fn value_assigned_to<'a>(
    script: &Script<'a>,
    variable: NodeId,
) -> Option<&'a Expression<'a>> {
    let nodes = script.semantic.nodes();
    let AstKind::AssignmentExpression(assignment) = nodes.parent_kind(variable) else {
        return None;
    };

    let is_target = assignment.left.span() == nodes.kind(variable).span();
    (is_target && assignment.operator.is_assign()).then_some(&assignment.right)
}

/// As `value_assigned_to`, where the assignment is a whole statement: the statement and the value.
pub(super) fn statement_assigning_to<'a>(
    script: &Script<'a>,
    variable: NodeId,
) -> Option<(Span, &'a Expression<'a>)> {
    let value = value_assigned_to(script, variable)?;
    match script.semantic.nodes().ancestor_kinds(variable).nth(1) {
        Some(AstKind::ExpressionStatement(statement)) => Some((statement.span, value)),
        _ => None,
    }
}
