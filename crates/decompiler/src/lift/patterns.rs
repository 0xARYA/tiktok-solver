//! Recognizes the pieces a normalized handler is written with.

use crate::extract::Role;
use crate::syntax::is_named;
use oxc::ast::ast::*;

use crate::lift::names::{self, DECRYPTED, FRAME, FRAME_IP, FRAME_REGISTERS, REGISTERS};
use crate::lift::operand::{Index, Operand};
use crate::lift::registers;

/// The parts of a comma list, or the expression itself when it is not one.
pub fn comma_parts<'e, 'a>(expression: &'e Expression<'a>) -> &'e [Expression<'a>] {
    match expression {
        Expression::SequenceExpression(sequence) => &sequence.expressions,
        only => std::slice::from_ref(only),
    }
}

/// `frame.<property>`
pub fn is_frame_property(expression: &Expression, property: &str) -> bool {
    matches!(expression, Expression::StaticMemberExpression(member) if is_frame_member(member, property))
}

/// `frame.ip`, as the target of an assignment.
pub fn is_instruction_pointer(target: &AssignmentTarget) -> bool {
    matches!(target, AssignmentTarget::StaticMemberExpression(member) if is_frame_member(member, FRAME_IP))
}

fn is_frame_member(member: &StaticMemberExpression, property: &str) -> bool {
    member.property.name == property && is_named(&member.object, FRAME)
}

/// `frame.regs[4]`
pub fn is_return_slot(slot: &ComputedMemberExpression) -> bool {
    is_frame_property(&slot.object, FRAME_REGISTERS)
        && index(&slot.expression) == Some(Index::Fixed(registers::RETURN))
}

/// The operand an expression stands for, when it takes no evaluation. `text` is its source.
pub fn atom(expression: &Expression, text: &str) -> Option<Operand> {
    match expression {
        Expression::Identifier(_) => operand_index(expression).map(Operand::Immediate),
        Expression::ComputedMemberExpression(member) => indexed_operand(member),
        Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::Void => {
            Some(Operand::Literal("undefined".to_string()))
        }
        _ if expression.is_literal() => Some(Operand::Literal(text.to_string())),
        _ => None,
    }
}

/// `REG[index]`, `NUMBERS[index]` or `STR[cipher][key]`
fn indexed_operand(member: &ComputedMemberExpression) -> Option<Operand> {
    match &member.object {
        registers if is_named(registers, REGISTERS) => register_at(&member.expression),
        numbers if is_named(numbers, Role::Numbers.name()) => {
            index(&member.expression).map(Operand::Number)
        }
        Expression::ComputedMemberExpression(strings) if is_named(&strings.object, DECRYPTED) => {
            Some(Operand::String {
                cipher: index(&strings.expression)?,
                key: index(&member.expression)?,
            })
        }
        _ => None,
    }
}

/// The register an index expression selects.
pub fn register_at(expression: &Expression) -> Option<Operand> {
    index(expression).map(Operand::Register)
}

fn index(expression: &Expression) -> Option<Index> {
    match expression {
        Expression::Identifier(_) => operand_index(expression).map(Index::Operand),
        Expression::NumericLiteral(number) => Some(Index::Fixed(number.value as u32)),
        _ => None,
    }
}

/// `__opN__` gives N.
pub fn operand_index(expression: &Expression) -> Option<usize> {
    match expression {
        Expression::Identifier(identifier) => names::operand_index(&identifier.name),
        _ => None,
    }
}

/// The value an object literal gives the property `name`.
pub fn property<'e, 'a>(
    object: &'e ObjectExpression<'a>,
    name: &str,
) -> Option<&'e Expression<'a>> {
    object
        .properties
        .iter()
        .find_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(property)
                if property.key.is_specific_static_name(name) =>
            {
                Some(&property.value)
            }
            _ => None,
        })
}
