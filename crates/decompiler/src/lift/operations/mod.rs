//! Splits a normalized handler into primitive operations.

mod effects;
mod statements;
mod stores;
mod upvalues;
mod values;

use crate::syntax::Script;
use oxc::ast::ast::*;
use oxc::span::GetSpan;

use upvalues::Ancestor;

use crate::lift::machine::Operation;
use crate::lift::mnemonic::Mnemonic;
use crate::lift::operand::Operand;
use crate::lift::patterns;

pub fn split(script: &Script) -> Vec<Operation> {
    let mut splitter = Splitter {
        script,
        operations: Vec::new(),
        ancestor: None,
    };

    let mut remaining = script.program.body.as_slice();
    while let [statement, rest @ ..] = remaining {
        remaining = match splitter.enumerate_keys(remaining) {
            Some(after) => after,
            None => {
                splitter.statement(statement);
                rest
            }
        };
    }

    splitter.operations
}

/// Its methods give the operation a piece of JavaScript performs, or `None` where there is no primitive for it.
struct Splitter<'s, 'a> {
    script: &'s Script<'a>,
    operations: Vec<Operation>,
    /// The local currently holding an ancestor frame, set by an ancestor walk.
    ancestor: Option<Ancestor>,
}

type Operands = Vec<Operand>;

impl Splitter<'_, '_> {
    /// Splits an expression evaluated for its effect, and keeps it as written where that fails.
    fn expression(&mut self, expression: &Expression) {
        let operation = match expression {
            Expression::AssignmentExpression(assignment)
                if assignment.operator == AssignmentOperator::Assign =>
            {
                self.assignment(assignment)
            }
            Expression::ConditionalExpression(conditional) => self.branch(conditional),
            Expression::CallExpression(call) => self.effect(call),
            _ => None,
        };
        self.push_or_keep(operation, expression);
    }

    fn push_or_keep(&mut self, operation: Option<Operation>, written: &impl GetSpan) {
        let operation = operation.unwrap_or_else(|| {
            let source = self.script.text(written.span()).to_string();
            Operation::new(Mnemonic::Expression, vec![Operand::Source(source)])
        });
        self.operations.push(operation);
    }

    fn atom(&self, expression: &Expression) -> Option<Operand> {
        patterns::atom(expression, self.script.text(expression.span()))
    }

    fn atoms<'e, 'a: 'e>(
        &self,
        expressions: impl IntoIterator<Item = &'e Expression<'a>>,
    ) -> Option<Operands> {
        expressions
            .into_iter()
            .map(|expression| self.atom(expression))
            .collect()
    }
}
