use std::collections::HashSet;

use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::SymbolId;

use crate::syntax::{Script, binding_symbol};

/// Which local names of a handler hold a frame.
pub struct Frames<'s, 'a> {
    script: &'s Script<'a>,
    parent_field: &'s str,
    /// Names bound to this activation's frame or to an ancestor's.
    names: HashSet<SymbolId>,
    /// Names that only ever mean this activation's frame.
    current: HashSet<SymbolId>,
}

impl<'s, 'a> Frames<'s, 'a> {
    pub fn of(script: &'s Script<'a>, parent_field: &'s str, handler: &Function<'a>) -> Self {
        let parameters = &handler.params.items;
        let frame = parameters
            .first()
            .and_then(|parameter| binding_symbol(&parameter.pattern));

        let mut frames = Self {
            script,
            parent_field,
            names: HashSet::from_iter(frame),
            current: HashSet::from_iter(frame),
        };
        if let Some(body) = &handler.body {
            frames.visit_function_body(body);
        }

        frames
    }

    /// `frame`, `frame.parent`, `frame.parent.parent`, ...
    pub fn is_frame(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Identifier(identifier) => self
                .script
                .symbol(identifier)
                .is_some_and(|symbol| self.names.contains(&symbol)),
            Expression::StaticMemberExpression(member) => {
                member.property.name == self.parent_field && self.is_frame(&member.object)
            }
            Expression::AssignmentExpression(assignment) => self.is_frame(&assignment.right),
            _ => false,
        }
    }

    pub fn is_current(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Identifier(identifier) => self
                .script
                .symbol(identifier)
                .is_some_and(|symbol| self.is_current_name(symbol)),
            Expression::AssignmentExpression(assignment) => self.is_alias(assignment),
            _ => false,
        }
    }

    /// `alias = frame`, where the alias never means anything else.
    pub fn is_alias(&self, assignment: &AssignmentExpression) -> bool {
        assigned_symbol(self.script, assignment).is_some_and(|symbol| self.is_current_name(symbol))
    }

    pub fn is_current_name(&self, symbol: SymbolId) -> bool {
        self.current.contains(&symbol)
    }
}

impl<'a> Visit<'a> for Frames<'_, 'a> {
    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        if let Some(symbol) = binding_symbol(&declarator.id)
            && let Some(init) = &declarator.init
            && self.is_frame(init)
        {
            self.names.insert(symbol);
            if self.is_current(init) && !self.script.is_reassigned(symbol) {
                self.current.insert(symbol);
            }
        }

        walk::walk_variable_declarator(self, declarator);
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        walk::walk_assignment_expression(self, assignment);

        if let Some(symbol) = assigned_symbol(self.script, assignment)
            && self.is_frame(&assignment.right)
        {
            self.names.insert(symbol);
            if self.is_current(&assignment.right) && self.script.is_assigned_once(symbol) {
                self.current.insert(symbol);
            }
        }
    }

    /// A helper written out in place, `function (f, ...) { ... }(frame, ...)`, names the frame again.
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::FunctionExpression(function) = &call.callee {
            for (parameter, argument) in function.params.items.iter().zip(&call.arguments) {
                if let Some(argument) = argument.as_expression()
                    && self.is_frame(argument)
                {
                    self.names.extend(binding_symbol(&parameter.pattern));
                }
            }
        }

        walk::walk_call_expression(self, call);
    }
}

fn assigned_symbol(script: &Script, assignment: &AssignmentExpression) -> Option<SymbolId> {
    match &assignment.left {
        AssignmentTarget::AssignmentTargetIdentifier(target)
            if assignment.operator == AssignmentOperator::Assign =>
        {
            script.symbol(target)
        }
        _ => None,
    }
}
