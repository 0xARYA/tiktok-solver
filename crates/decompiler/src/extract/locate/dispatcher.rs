use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};

use super::frame::{Fields, FrameObject};
use crate::error::{Error, Result};
use crate::extract::image::ByteOrder;

/// What the dispatcher's own code tells: how it uses its frame, and which names it reaches for.
pub struct Dispatcher<'a> {
    pub fields: Fields<'a>,
    pub byte_order: ByteOrder,
    pub bytecode_name: &'a str,
    pub handlers_name: &'a str,
    pub halt_name: &'a str,
}

impl<'a> Dispatcher<'a> {
    pub fn of(function: &Function<'a>) -> Result<Self> {
        let frame = FrameObject::of(function).ok_or(Error::NotFound("dispatcher frame"))?;
        let body = function
            .body
            .as_ref()
            .ok_or(Error::NotFound("dispatcher body"))?;

        let mut usage = Usage::of_frame(frame.name);
        usage.visit_function_body(body);

        let registers = usage.registers.ok_or(Error::NotFound("register array"))?;
        let tries = usage.tries.ok_or(Error::NotFound("try stack"))?;
        let pending = frame
            .arrays
            .into_iter()
            .find(|name| *name != registers && *name != tries)
            .ok_or(Error::NotFound("pending-completion array"))?;
        let (bytecode_name, byte_order) =
            usage.opcode_fetch.ok_or(Error::NotFound("opcode fetch"))?;

        Ok(Self {
            fields: Fields {
                ip: frame.ip,
                parent: frame.parent,
                boundary: frame.boundary,
                registers,
                tries,
                pending,
            },
            byte_order,
            bytecode_name,
            handlers_name: usage
                .handlers
                .ok_or(Error::NotFound("handler table name"))?,
            halt_name: usage.halt.ok_or(Error::NotFound("halt sentinel"))?,
        })
    }
}

/// What the dispatcher's body does with its frame and with the variables around it.
struct Usage<'a> {
    frame: &'a str,
    registers: Option<&'a str>,
    tries: Option<&'a str>,
    halt: Option<&'a str>,
    handlers: Option<&'a str>,
    /// The name of the bytecode, and the order in which two of its bytes make an opcode.
    opcode_fetch: Option<(&'a str, ByteOrder)>,
}

impl<'a> Usage<'a> {
    fn of_frame(frame: &'a str) -> Self {
        Self {
            frame,
            registers: None,
            tries: None,
            halt: None,
            handlers: None,
            opcode_fetch: None,
        }
    }

    /// `frame.<property>` gives the property.
    fn frame_property(&self, expression: &Expression<'a>) -> Option<&'a str> {
        match expression {
            Expression::StaticMemberExpression(member) if self.is_frame(&member.object) => {
                Some(member.property.name.as_str())
            }
            _ => None,
        }
    }

    /// The frame variable, or the assignment that fills it.
    fn is_frame(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Identifier(object) => object.name == self.frame,
            Expression::AssignmentExpression(assignment) => match &assignment.left {
                AssignmentTarget::AssignmentTargetIdentifier(target) => target.name == self.frame,
                _ => false,
            },
            _ => false,
        }
    }
}

impl<'a> Visit<'a> for Usage<'a> {
    /// `frame.registers[0] = null` and `frame.registers[4] = HALT`
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if let AssignmentTarget::ComputedMemberExpression(target) = &assignment.left
            && let Some(property) = self.frame_property(&target.object)
            && let Expression::NumericLiteral(slot) = &target.expression
        {
            match (slot.value as u32, &assignment.right) {
                (0, Expression::NullLiteral(_)) => self.registers = Some(property),
                (4, Expression::Identifier(sentinel)) => self.halt = Some(sentinel.name.as_str()),
                _ => {}
            }
        }

        walk::walk_assignment_expression(self, assignment);
    }

    /// `frame.tries.length` comes before the length of any other array.
    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if member.property.name == "length"
            && self.tries.is_none()
            && let Some(property) = self.frame_property(&member.object)
        {
            self.tries = Some(property);
        }

        walk::walk_static_member_expression(self, member);
    }

    /// `handlers[...](frame)`
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::ComputedMemberExpression(callee) = &call.callee
            && let Expression::Identifier(table) = &callee.object
            && let [Argument::Identifier(argument)] = call.arguments.as_slice()
            && argument.name == self.frame
        {
            self.handlers = Some(table.name.as_str());
        }

        walk::walk_call_expression(self, call);
    }

    fn visit_binary_expression(&mut self, binary: &BinaryExpression<'a>) {
        if self.opcode_fetch.is_none() {
            self.opcode_fetch = opcode_fetch(binary);
        }

        walk::walk_binary_expression(self, binary);
    }
}

/// `bytecode[...] | bytecode[...] << 8`, or with the shifted byte first.
fn opcode_fetch<'a>(binary: &BinaryExpression<'a>) -> Option<(&'a str, ByteOrder)> {
    if binary.operator != BinaryOperator::BitwiseOR {
        return None;
    }

    let (left, right) = (&binary.left, &binary.right);
    if let Some(bytecode) = byte_read(left)
        && shifted_byte_read(right).is_some()
    {
        Some((bytecode, ByteOrder::Little))
    } else if let Some(bytecode) = shifted_byte_read(left)
        && byte_read(right).is_some()
    {
        Some((bytecode, ByteOrder::Big))
    } else {
        None
    }
}

fn shifted_byte_read<'a>(expression: &Expression<'a>) -> Option<&'a str> {
    match expression {
        Expression::BinaryExpression(shift) if shift.operator == BinaryOperator::ShiftLeft => {
            byte_read(&shift.left)
        }
        _ => None,
    }
}

/// `bytecode[...]` gives the name of the bytecode.
fn byte_read<'a>(expression: &Expression<'a>) -> Option<&'a str> {
    let Expression::ComputedMemberExpression(member) = expression else {
        return None;
    };

    match &member.object {
        Expression::Identifier(object) => Some(object.name.as_str()),
        _ => None,
    }
}
