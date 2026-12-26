//! Expressions that give a value.

use crate::extract::Role;
use crate::syntax::is_named;
use oxc::ast::ast::*;

use super::{Operands, Splitter};
use crate::lift::mnemonic::Mnemonic;
use crate::lift::names::{CLOSURE, FRAME_PENDING, REGISTERS};
use crate::lift::operand::Operand;
use crate::lift::patterns::{is_frame_property, operand_index, register_at};

impl Splitter<'_, '_> {
    /// The operation that computes `expression`, without its destination.
    pub(super) fn value(&self, expression: &Expression) -> Option<(Mnemonic, Operands)> {
        if let Some(atom) = self.atom(expression) {
            let mnemonic = match atom {
                Operand::Register(_) => Mnemonic::Move,
                Operand::String { .. } => Mnemonic::LoadString,
                _ => Mnemonic::LoadConstant,
            };
            return Some((mnemonic, vec![atom]));
        }

        match expression {
            Expression::ArrayExpression(array) if array.elements.is_empty() => {
                Some((Mnemonic::NewArray, vec![]))
            }
            Expression::ObjectExpression(object) if object.properties.is_empty() => {
                Some((Mnemonic::NewObject, vec![]))
            }
            Expression::StaticMemberExpression(member) if is_caught_value(member) => {
                Some((Mnemonic::Catch, vec![]))
            }
            Expression::ComputedMemberExpression(member) => self.member(member),
            Expression::BinaryExpression(binary) => {
                let operands = self.atoms([&binary.left, &binary.right])?;
                Some((Mnemonic::Binary(binary.operator), operands))
            }
            Expression::UnaryExpression(unary) => self.unary(unary),
            Expression::UpdateExpression(update) => self.update(update),
            Expression::CallExpression(call) => self.call(call),
            Expression::NewExpression(new) => self.construct(new),
            _ => None,
        }
    }

    fn member(&self, member: &ComputedMemberExpression) -> Option<(Mnemonic, Operands)> {
        if is_named(&member.object, Role::Global.name()) {
            return Some((Mnemonic::GetGlobal, vec![self.atom(&member.expression)?]));
        }

        let operands = self.atoms([&member.object, &member.expression])?;
        Some((Mnemonic::GetProperty, operands))
    }

    fn unary(&self, unary: &UnaryExpression) -> Option<(Mnemonic, Operands)> {
        if let (UnaryOperator::Delete, Expression::ComputedMemberExpression(member)) =
            (unary.operator, &unary.argument)
        {
            let operands = self.atoms([&member.object, &member.expression])?;
            return Some((Mnemonic::DeleteProperty, operands));
        }

        let mnemonic = Mnemonic::unary(unary.operator)?;
        Some((mnemonic, vec![self.atom(&unary.argument)?]))
    }

    /// `REG[x]++` and `REG[x]--`
    fn update(&self, update: &UpdateExpression) -> Option<(Mnemonic, Operands)> {
        let SimpleAssignmentTarget::ComputedMemberExpression(target) = &update.argument else {
            return None;
        };
        if update.prefix || !is_named(&target.object, REGISTERS) {
            return None;
        }

        let mnemonic = match update.operator {
            UpdateOperator::Increment => Mnemonic::PostIncrement,
            UpdateOperator::Decrement => Mnemonic::PostDecrement,
        };
        Some((mnemonic, vec![register_at(&target.expression)?]))
    }

    /// `callee.call(this, ...)`, `callee.apply(this, list)`, `closure(ip, boundary)` and `type_of(value)`
    pub(super) fn call(&self, call: &CallExpression) -> Option<(Mnemonic, Operands)> {
        let arguments = expressions(&call.arguments)?;
        if is_named(&call.callee, CLOSURE) {
            return Some((Mnemonic::Closure, self.atoms(arguments)?));
        }
        if is_named(&call.callee, Role::TypeOf.name()) {
            return Some((Mnemonic::TypeOf, self.atoms(arguments)?));
        }

        let Expression::StaticMemberExpression(callee) = &call.callee else {
            return None;
        };
        let mnemonic = match callee.property.name.as_str() {
            "call" => Mnemonic::Call,
            "apply" => Mnemonic::Apply,
            _ => return None,
        };

        let mut operands = vec![self.atom(&callee.object)?];
        operands.extend(self.atoms(arguments)?);
        Some((mnemonic, operands))
    }

    /// `new constructor(...)`, where the constructor is a register or a global such as `RegExp`.
    fn construct(&self, new: &NewExpression) -> Option<(Mnemonic, Operands)> {
        let constructor = match &new.callee {
            Expression::Identifier(global) if operand_index(&new.callee).is_none() => {
                Operand::Global(global.name.to_string())
            }
            constructor => self.atom(constructor)?,
        };

        let mut operands = vec![constructor];
        operands.extend(self.atoms(expressions(&new.arguments)?)?);
        Some((Mnemonic::New, operands))
    }
}

/// `frame.pending.pop().v`
fn is_caught_value(member: &StaticMemberExpression) -> bool {
    let Expression::CallExpression(pop) = &member.object else {
        return false;
    };
    let Expression::StaticMemberExpression(callee) = &pop.callee else {
        return false;
    };

    member.property.name == "v"
        && callee.property.name == "pop"
        && is_frame_property(&callee.object, FRAME_PENDING)
}

/// The arguments as expressions, unless one is a spread.
pub(super) fn expressions<'e, 'a>(
    arguments: &'e [Argument<'a>],
) -> Option<Vec<&'e Expression<'a>>> {
    arguments.iter().map(Argument::as_expression).collect()
}
