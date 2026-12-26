//! The ways a box variable can appear in the program.

use crate::decompile::rewrite::assignments::plain_assignment;
use crate::syntax::{Edits, Script};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, SymbolId};
use oxc::span::{GetSpan, Span};

/// One way a box variable appears in the program.
pub enum Use<'a> {
    /// `box.v`
    Access(Span),
    /// `box = { v: value }` or `var box = { v: value }`
    Creation {
        node: NodeId,
        whole: Span,
        value: &'a Expression<'a>,
    },
    /// `box = other;`, taking a copy of an enclosing function's box
    Copy { statement: Span, of: SymbolId },
    /// `var box`, with no value
    Declaration(Span),
    /// The right side of a copy.
    Copied,
    /// Anything else: the box itself is passed around.
    Escape,
}

impl Use<'_> {
    pub fn rewrite(&self, variable: &str, edits: &mut Edits) {
        match self {
            Use::Access(span) | Use::Declaration(span) => edits.replace(*span, variable),
            // The value stays in place, since it may mention other boxes.
            Use::Creation { whole, value, .. } => {
                let is_list = matches!(value, Expression::SequenceExpression(_));
                let (open, close) = if is_list { ("(", ")") } else { ("", "") };

                let value = value.span();
                edits.replace(
                    Span::new(whole.start, value.start),
                    format!("{variable} = {open}"),
                );
                edits.replace(Span::new(value.end, whole.end), close);
            }
            Use::Copy { statement, .. } => edits.delete(*statement),
            Use::Copied | Use::Escape => {}
        }
    }

    /// The variable whose box this use copies.
    pub fn copied_from(&self) -> Option<SymbolId> {
        match self {
            Use::Copy { of, .. } => Some(*of),
            _ => None,
        }
    }

    /// The node that makes a new box.
    pub fn creation(&self) -> Option<NodeId> {
        match self {
            Use::Creation { node, .. } => Some(*node),
            _ => None,
        }
    }
}

/// Whether the variable is named as the decompiler names a boxed register: `b<register>_<function>`.
pub fn is_box(script: &Script, symbol: SymbolId) -> bool {
    let name = script.semantic.scoping().symbol_name(symbol);
    let Some((register, function)) = name.strip_prefix('b').and_then(|rest| rest.split_once('_'))
    else {
        return false;
    };

    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number(register) && is_number(function)
}

/// Every use of a box variable, its declaration first.
pub fn uses_of<'a>(script: &Script<'a>, symbol: SymbolId) -> Vec<Use<'a>> {
    let references = script
        .semantic
        .symbol_references(symbol)
        .map(|reference| reference_use(script, reference.node_id()));
    std::iter::once(declaration_use(script, symbol))
        .chain(references)
        .collect()
}

fn declaration_use<'a>(script: &Script<'a>, symbol: SymbolId) -> Use<'a> {
    let declaration = script.semantic.symbol_declaration(symbol);
    let AstKind::VariableDeclarator(declarator) = declaration.kind() else {
        return Use::Escape;
    };
    let Some(init) = &declarator.init else {
        return Use::Declaration(declarator.span);
    };

    match boxed_value(init) {
        Some(value) => Use::Creation {
            node: declaration.id(),
            whole: declarator.span,
            value,
        },
        None => Use::Escape,
    }
}

fn reference_use<'a>(script: &Script<'a>, reference: NodeId) -> Use<'a> {
    let nodes = script.semantic.nodes();
    let named = nodes.kind(reference).span();

    match nodes.parent_kind(reference) {
        AstKind::StaticMemberExpression(member)
            if member.property.name == "v" && member.object.span() == named =>
        {
            Use::Access(member.span)
        }
        AstKind::AssignmentExpression(assignment) if assignment.left.span() == named => {
            assigned_use(script, reference, assignment)
        }
        AstKind::AssignmentExpression(assignment) if assigns_to_a_box(script, assignment) => {
            Use::Copied
        }
        _ => Use::Escape,
    }
}

/// What assigning to a box variable means: making its box, or copying another's.
fn assigned_use<'a>(
    script: &Script<'a>,
    reference: NodeId,
    assignment: &'a AssignmentExpression<'a>,
) -> Use<'a> {
    let nodes = script.semantic.nodes();
    if let Some(value) = boxed_value(&assignment.right) {
        return Use::Creation {
            node: nodes.parent_id(reference),
            whole: assignment.span,
            value,
        };
    }

    if let Expression::Identifier(other) = &assignment.right
        && let Some(of) = script.symbol(other)
        && is_box(script, of)
        && let Some(AstKind::ExpressionStatement(statement)) =
            nodes.ancestor_kinds(reference).nth(1)
    {
        return Use::Copy {
            statement: statement.span,
            of,
        };
    }
    Use::Escape
}

fn assigns_to_a_box(script: &Script, assignment: &AssignmentExpression) -> bool {
    plain_assignment(script, assignment).is_some_and(|(variable, _)| is_box(script, variable))
}

/// `{ v: value }` gives the value.
fn boxed_value<'e, 'a>(expression: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
    let Expression::ObjectExpression(object) = expression else {
        return None;
    };
    match object.properties.as_slice() {
        [ObjectPropertyKind::ObjectProperty(property)]
            if property.key.is_specific_static_name("v") =>
        {
            Some(&property.value)
        }
        _ => None,
    }
}
