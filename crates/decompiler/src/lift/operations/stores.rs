//! Assignments: to a register, to a property, to the instruction pointer.

use crate::extract::Role;
use crate::syntax::is_named;
use oxc::ast::ast::*;

use super::Splitter;
use crate::lift::machine::Operation;
use crate::lift::mnemonic::Mnemonic;
use crate::lift::names::{FRAME_REGISTERS, REGISTERS};
use crate::lift::operand::Operand;
use crate::lift::patterns::{
    is_frame_property, is_instruction_pointer, is_return_slot, property, register_at,
};

impl Splitter<'_, '_> {
    pub(super) fn assignment(&mut self, assignment: &AssignmentExpression) -> Option<Operation> {
        let value = &assignment.right;

        match &assignment.left {
            target if is_instruction_pointer(target) => {
                Some(Operation::new(Mnemonic::Jump, vec![self.atom(value)?]))
            }
            AssignmentTarget::ComputedMemberExpression(target)
                if is_named(&target.object, REGISTERS) =>
            {
                self.load(register_at(&target.expression)?, value)
            }
            AssignmentTarget::ComputedMemberExpression(target)
                if is_frame_property(&target.object, FRAME_REGISTERS) =>
            {
                self.raw_store(target, value)
            }
            AssignmentTarget::ComputedMemberExpression(target) => {
                let operands = self.atoms([&target.object, &target.expression, value])?;
                Some(Operation::new(Mnemonic::SetProperty, operands))
            }
            _ => None,
        }
    }

    /// `destination = value`, where the value may itself be a property store, which then comes first.
    fn load(&mut self, destination: Operand, value: &Expression) -> Option<Operation> {
        if let Expression::AssignmentExpression(store) = value {
            let stored = self.atom(&store.right)?;
            let store = self.assignment(store)?;
            self.operations.push(store);
            return Some(Operation::new(Mnemonic::Move, vec![destination, stored]));
        }

        let (mnemonic, mut operands) = self.value(value)?;
        operands.insert(0, destination);
        Some(Operation::new(mnemonic, operands))
    }

    /// `frame.regs[4] = value` returns, `frame.regs[n] = cell(value)` boxes a register,
    /// and `frame.regs[n] = ancestor.regs[m]` shares an ancestor's cell.
    fn raw_store(
        &self,
        target: &ComputedMemberExpression,
        value: &Expression,
    ) -> Option<Operation> {
        if is_return_slot(target) {
            return Some(Operation::new(Mnemonic::Return, vec![self.atom(value)?]));
        }

        let register = register_at(&target.expression)?;
        if let Some((depth, source)) = self.ancestor_register(value) {
            let operands = vec![register, depth, source];
            return Some(Operation::new(Mnemonic::Upvalue, operands));
        }

        let initial = self.atom(boxed_value(value)?)?;
        Some(Operation::new(Mnemonic::Box, vec![register, initial]))
    }

    /// `test ? frame.ip = taken : frame.ip = otherwise`
    pub(super) fn branch(&self, conditional: &ConditionalExpression) -> Option<Operation> {
        let target = |arm: &Expression| match arm {
            Expression::AssignmentExpression(jump) if is_instruction_pointer(&jump.left) => {
                self.atom(&jump.right)
            }
            _ => None,
        };
        let operands = vec![
            self.atom(&conditional.test)?,
            target(&conditional.consequent)?,
            target(&conditional.alternate)?,
        ];
        Some(Operation::new(Mnemonic::Branch, operands))
    }
}

/// The initial value of a new box: `cell(value)` or `{ v: value }`.
fn boxed_value<'e, 'a>(value: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
    match value {
        Expression::CallExpression(call) if is_named(&call.callee, Role::Cell.name()) => {
            match call.arguments.as_slice() {
                [initial] => initial.as_expression(),
                _ => None,
            }
        }
        Expression::ObjectExpression(object) if object.properties.len() == 1 => {
            property(object, "v")
        }
        _ => None,
    }
}
