//! Registers of an enclosing function, reached by walking up the frames.

use crate::lift::names::{FRAME_PARENT, FRAME_REGISTERS};
use crate::syntax::is_named;
use oxc::ast::ast::*;

use super::Splitter;
use crate::lift::operand::Operand;
use crate::lift::patterns::register_at;

/// A local that an ancestor walk left pointing `depth` frames up.
pub struct Ancestor {
    name: String,
    depth: Operand,
}

impl Splitter<'_, '_> {
    /// `for (var a = frame, i = 0; i < depth; i++) a = a.parent;`
    ///
    /// The initializer may first finish the previous walk: `for (frame.regs[n] = a.regs[m], a = frame, i = 0; ...)`.
    pub(super) fn ancestor_walk(&mut self, walk: &ForStatement) -> Option<()> {
        let Some(Expression::BinaryExpression(test)) = &walk.test else {
            return None;
        };
        let Statement::ExpressionStatement(step) = &walk.body else {
            return None;
        };
        let Expression::AssignmentExpression(step) = &step.expression else {
            return None;
        };
        let AssignmentTarget::AssignmentTargetIdentifier(ancestor) = &step.left else {
            return None;
        };

        let climbs = matches!(&step.right, Expression::StaticMemberExpression(parent) if parent.property.name == FRAME_PARENT && is_named(&parent.object, &ancestor.name));
        if !climbs || test.operator != BinaryOperator::LessThan {
            return None;
        }

        let depth = self.atom(&test.right)?;

        if let Some(ForStatementInit::SequenceExpression(initializer)) = &walk.init {
            let finishing = initializer
                .expressions
                .iter()
                .take_while(|expression| !assigns_local(expression));
            for expression in finishing {
                self.expression(expression);
            }
        }

        self.ancestor = Some(Ancestor {
            name: ancestor.name.to_string(),
            depth,
        });
        Some(())
    }

    /// `ancestor.regs[m]` gives how many frames up the ancestor is, and its register.
    pub(super) fn ancestor_register(&self, value: &Expression) -> Option<(Operand, Operand)> {
        let Expression::ComputedMemberExpression(source) = value else {
            return None;
        };
        let Expression::StaticMemberExpression(registers) = &source.object else {
            return None;
        };

        let ancestor = self.ancestor.as_ref()?;
        if registers.property.name != FRAME_REGISTERS
            || !is_named(&registers.object, &ancestor.name)
        {
            return None;
        }

        Some((ancestor.depth.clone(), register_at(&source.expression)?))
    }
}

fn assigns_local(expression: &Expression) -> bool {
    matches!(expression, Expression::AssignmentExpression(assignment) if matches!(assignment.left, AssignmentTarget::AssignmentTargetIdentifier(_)))
}
