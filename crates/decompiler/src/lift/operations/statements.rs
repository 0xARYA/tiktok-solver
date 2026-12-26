//! Statements of a handler body.

use crate::syntax::{binding_name, is_named};
use oxc::ast::ast::*;
use oxc::span::GetSpan;

use super::Splitter;
use crate::lift::machine::Operation;
use crate::lift::mnemonic::Mnemonic;
use crate::lift::names::{FRAME_PENDING, REGISTERS};
use crate::lift::patterns::{comma_parts, is_frame_property, register_at};

impl Splitter<'_, '_> {
    pub(super) fn statement(&mut self, statement: &Statement) {
        let operation = match statement {
            Statement::ExpressionStatement(statement) => {
                for expression in comma_parts(&statement.expression) {
                    self.expression(expression);
                }
                return;
            }
            Statement::ForStatement(walk) if self.ancestor_walk(walk).is_some() => return,
            Statement::ThrowStatement(throw) => self.throw(&throw.argument),
            Statement::IfStatement(resume) if is_pending_check(&resume.test) => {
                Some(Operation::new(Mnemonic::EndFinally, vec![]))
            }
            _ => None,
        };
        self.push_or_keep(operation, statement);
    }

    /// `throw value`, where the value may be built first: `throw REG[a] = new REG[b](...), REG[a]`.
    fn throw(&mut self, argument: &Expression) -> Option<Operation> {
        let (thrown, built_first) = comma_parts(argument).split_last()?;
        let thrown = self.atom(thrown)?;

        for expression in built_first {
            self.expression(expression);
        }

        Some(Operation::new(Mnemonic::Throw, vec![thrown]))
    }

    /// `var keys = []; for (var key in object) keys.push(key); destination = keys;`
    /// Returns the statements after the idiom.
    pub(super) fn enumerate_keys<'e, 'a>(
        &mut self,
        statements: &'e [Statement<'a>],
    ) -> Option<&'e [Statement<'a>]> {
        let [
            Statement::VariableDeclaration(declaration),
            Statement::ForInStatement(each),
            Statement::ExpressionStatement(store),
            rest @ ..,
        ] = statements
        else {
            return None;
        };
        let [keys] = declaration.declarations.as_slice() else {
            return None;
        };
        let Expression::AssignmentExpression(store) = &store.expression else {
            return None;
        };
        let AssignmentTarget::ComputedMemberExpression(destination) = &store.left else {
            return None;
        };

        let keys = binding_name(&keys.id)?;
        let body = self.script.text(each.body.span());
        let collects_keys = body.starts_with(&format!("{keys}.push("));
        let stores_keys = is_named(&store.right, keys) && is_named(&destination.object, REGISTERS);
        if !collects_keys || !stores_keys {
            return None;
        }

        let destination = register_at(&destination.expression)?;
        let object = self.atom(&each.right)?;
        self.operations
            .push(Operation::new(Mnemonic::Keys, vec![destination, object]));
        Some(rest)
    }
}

/// `frame.pending.length > 0`: the test that opens the end-of-finally handler.
fn is_pending_check(test: &Expression) -> bool {
    let Expression::BinaryExpression(comparison) = test else {
        return false;
    };
    matches!(&comparison.left, Expression::StaticMemberExpression(length) if length.property.name == "length" && is_frame_property(&length.object, FRAME_PENDING))
}
