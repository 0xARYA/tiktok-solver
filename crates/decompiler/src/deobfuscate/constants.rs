//! `values = [16, 8]; ... values[1]` becomes `8`, and the array goes away.

use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, SymbolId};
use oxc::span::{GetSpan, Span};

use crate::deobfuscate::indexed::{self, IndexedRead};
use crate::syntax::{Edits, Script, binding_symbol};

pub fn inline(script: &Script) -> Edits {
    let mut edits = Edits::default();
    let mut removed = Vec::new();

    for variable in script.semantic.scoping().symbol_ids() {
        if let Some(constants) = ConstantArray::of(script, variable) {
            constants.inline_reads(script, &mut edits);
            removed.push(constants);
        }
    }

    remove_assignments(script, &removed, &mut edits);
    remove_variables(script, &removed, &mut edits);
    edits
}

/// A variable assigned one array of literals, once, and only ever read by literal index.
struct ConstantArray<'a> {
    variable: SymbolId,
    values: Vec<String>,
    reads: Vec<IndexedRead<'a>>,
    assignment: Span,
    /// `(values = [16, 8])[1]`: the assignment is itself read from.
    direct_read: Option<IndexedRead<'a>>,
}

impl<'a> ConstantArray<'a> {
    fn of(script: &Script<'a>, variable: SymbolId) -> Option<Self> {
        let (node, assignment) = only_assignment(script, variable)?;
        let Expression::ArrayExpression(array) = &assignment.right else {
            return None;
        };

        let values: Vec<String> = array
            .elements
            .iter()
            .map(|element| constant(script, element.as_expression()?))
            .collect::<Option<_>>()?;

        let nodes = script.semantic.nodes();
        let is_discarded = match nodes.parent_kind(node) {
            AstKind::ExpressionStatement(_) => true,
            AstKind::SequenceExpression(sequence) => {
                sequence.expressions.last()?.span() != assignment.span
            }
            _ => false,
        };
        let direct_read = indexed::read(script, nodes.parent_id(node));
        let is_removable = is_discarded || direct_read.is_some();

        let reads = indexed::reads(script, variable)?;
        let is_in_range = |read: &IndexedRead| read.index < values.len();
        let can_be_inlined = reads.iter().chain(&direct_read).all(is_in_range);

        (is_removable && can_be_inlined).then_some(Self {
            variable,
            values,
            reads,
            assignment: assignment.span,
            direct_read,
        })
    }

    fn inline_reads(&self, script: &Script, edits: &mut Edits) {
        for read in self.reads.iter().chain(&self.direct_read) {
            let value = indexed::spaced(script, read.member.span, &self.values[read.index]);
            edits.replace(read.member.span, value);
        }
    }
}

fn only_assignment<'a>(
    script: &Script<'a>,
    variable: SymbolId,
) -> Option<(NodeId, &'a AssignmentExpression<'a>)> {
    if !script.is_assigned_once(variable) {
        return None;
    }

    let write = script
        .semantic
        .scoping()
        .get_resolved_references(variable)
        .find(|reference| reference.is_write())?;
    let nodes = script.semantic.nodes();
    let parent = nodes.parent_id(write.node_id());

    match nodes.kind(parent) {
        AstKind::AssignmentExpression(assignment)
            if assignment.operator == AssignmentOperator::Assign =>
        {
            Some((parent, assignment))
        }
        _ => None,
    }
}

/// The source text of a literal, in parentheses where it has an operator.
fn constant(script: &Script, expression: &Expression) -> Option<String> {
    let text = script.text(expression.span());
    match expression {
        Expression::NumericLiteral(_)
        | Expression::StringLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_) => Some(text.to_string()),

        // Without these flags a pattern keeps no position between uses, so every copy acts the same.
        Expression::RegExpLiteral(pattern)
            if !pattern
                .regex
                .flags
                .intersects(RegExpFlags::G | RegExpFlags::Y) =>
        {
            Some(text.to_string())
        }

        Expression::UnaryExpression(unary) => {
            constant(script, &unary.argument).map(|_| format!("({text})"))
        }
        _ => None,
    }
}

fn remove_assignments(script: &Script, removed: &[ConstantArray], edits: &mut Edits) {
    let is_removed = |span: Span| {
        removed
            .iter()
            .any(|constants| constants.direct_read.is_none() && constants.assignment == span)
    };

    for node in script.semantic.nodes().iter() {
        match node.kind() {
            AstKind::ExpressionStatement(statement) => match &statement.expression {
                Expression::SequenceExpression(sequence) => {
                    let mut expressions = sequence.expressions.iter().map(GetSpan::span);
                    if let Some(first_kept) = expressions.find(|span| !is_removed(*span)) {
                        keep_an_expression(script, first_kept, edits);
                    }
                }
                expression if is_removed(expression.span()) => {
                    // As the only statement of a branch or a loop, it leaves an empty one behind.
                    let is_in_list = matches!(
                        script.semantic.nodes().parent_kind(node.id()),
                        AstKind::FunctionBody(_)
                            | AstKind::BlockStatement(_)
                            | AstKind::SwitchCase(_)
                            | AstKind::Program(_)
                    );
                    edits.replace(statement.span, if is_in_list { "" } else { ";" });
                }
                _ => {}
            },

            AstKind::SequenceExpression(sequence) => {
                let expressions = sequence.expressions.iter().map(GetSpan::span);
                let flags: Vec<bool> = expressions.clone().map(is_removed).collect();
                let items: Vec<Span> = expressions
                    .map(|span| with_parentheses(script, span))
                    .collect();
                edits.remove_items(&items, &flags);
            }

            _ => {}
        }
    }
}

/// The tree leaves parentheses out, so a span of its own never covers them.
fn with_parentheses(script: &Script, mut span: Span) -> Span {
    let source = script.source.as_bytes();
    let is_at = |position: Option<u32>, byte| {
        position.is_some_and(|position| source.get(position as usize) == Some(&byte))
    };

    while is_at(span.start.checked_sub(1), b'(') && is_at(Some(span.end), b')') {
        span = Span::new(span.start - 1, span.end + 1);
    }

    span
}

/// A statement that now starts with `function` would parse as a declaration.
fn keep_an_expression(script: &Script, start: Span, edits: &mut Edits) {
    if script.text(start).starts_with("function") {
        edits.replace(Span::empty(start.start), "!");
    }
}

fn remove_variables(script: &Script, removed: &[ConstantArray], edits: &mut Edits) {
    let is_removed = |declarator: &VariableDeclarator| {
        binding_symbol(&declarator.id)
            .is_some_and(|symbol| removed.iter().any(|constants| constants.variable == symbol))
    };

    for node in script.semantic.nodes().iter() {
        if let AstKind::VariableDeclaration(declaration) = node.kind() {
            let flags: Vec<bool> = declaration.declarations.iter().map(is_removed).collect();

            if flags.contains(&true) {
                edits.remove_declarators(declaration, &flags);
            }
        }
    }
}
