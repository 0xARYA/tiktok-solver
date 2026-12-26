use crate::syntax::{Edits, binding_symbol};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use super::trace::Trace;
use crate::lift::patterns::comma_parts;

/// Removes the declarations and assignments of every local the trace followed to the end.
pub struct Apply<'t, 's, 'a> {
    pub trace: &'t Trace<'s, 'a>,
    pub edits: Edits,
}

impl Apply<'_, '_, '_> {
    fn is_followed_assignment(&self, expression: &Expression) -> bool {
        matches!(expression, Expression::AssignmentExpression(assignment) if self.trace.definition(assignment).is_some())
    }
}

impl<'a> Visit<'a> for Apply<'_, '_, 'a> {
    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'a>) {
        let is_followed = |declarator: &VariableDeclarator| {
            binding_symbol(&declarator.id).is_some_and(|symbol| self.trace.is_followed(symbol))
        };
        let removed: Vec<bool> = declaration.declarations.iter().map(is_followed).collect();
        if removed.contains(&true) {
            self.edits.remove_declarators(declaration, &removed);
        }

        walk::walk_variable_declaration(self, declaration);
    }

    /// An assignment whose value nothing uses disappears with its statement or list position.
    fn visit_expression_statement(&mut self, statement: &ExpressionStatement<'a>) {
        let expressions = comma_parts(&statement.expression);
        let spans: Vec<Span> = expressions.iter().map(GetSpan::span).collect();
        let removed: Vec<bool> = expressions
            .iter()
            .map(|expression| self.is_followed_assignment(expression))
            .collect();
        if !self.edits.remove_items(&spans, &removed) {
            self.edits.delete(statement.span);
        }

        for (expression, is_removed) in expressions.iter().zip(removed) {
            if !is_removed {
                self.visit_expression(expression);
            }
        }
    }

    /// An assignment used for its value leaves the value behind.
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        match self.trace.definition(assignment) {
            Some(constant) => self.edits.replace(assignment.span, constant),
            None => walk::walk_assignment_expression(self, assignment),
        }
    }
}
