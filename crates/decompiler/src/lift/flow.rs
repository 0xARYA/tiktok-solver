use crate::extract::{Entry, Role};
use crate::syntax::{Script, is_named};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};

use crate::lift::machine::{Closure, Flow};
use crate::lift::names::{CLOSURE, REGISTERS};
use crate::lift::patterns::{comma_parts, is_instruction_pointer, is_return_slot, operand_index};

/// Reads where control goes after a simplified handler, and which functions it creates.
pub fn analyze(script: &Script, has_operands: bool) -> (Flow, Vec<Closure>) {
    let mut scan = Scan::default();
    scan.visit_program(script.program);

    let statements = &script.program.body;
    let returns = !has_operands && scan.sets_return_register;
    let transfers = statements.iter().any(statement_transfers);
    let written_registers = statements
        .iter()
        .flat_map(unconditional_expressions)
        .filter_map(written_register)
        .collect();

    let flow = Flow {
        falls_through: !returns && !transfers,
        jumps: scan.jumps,
        written_registers,
    };
    (flow, scan.closures)
}

#[derive(Default)]
struct Scan {
    closures: Vec<Closure>,
    jumps: Vec<usize>,
    sets_return_register: bool,
}

impl<'a> Visit<'a> for Scan {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        match call.arguments.as_slice() {
            [ip, boundary] if is_named(&call.callee, CLOSURE) => {
                self.closures.extend(closure(ip, boundary))
            }
            [ip, _, _, _, _, boundary] if is_named(&call.callee, Role::Enter.name()) => {
                self.closures.extend(closure(ip, boundary))
            }
            _ => {}
        }

        walk::walk_call_expression(self, call);
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        match &assignment.left {
            AssignmentTarget::ComputedMemberExpression(slot) if is_return_slot(slot) => {
                self.sets_return_register = true
            }
            target if is_instruction_pointer(target) => {
                self.jumps.extend(operand_index(&assignment.right))
            }
            _ => {}
        }

        walk::walk_assignment_expression(self, assignment);
    }
}

fn closure(ip: &Argument, boundary: &Argument) -> Option<Closure> {
    let (ip, boundary) = (ip.as_expression()?, boundary.as_expression()?);
    if let (Expression::NumericLiteral(ip), Expression::NumericLiteral(boundary)) = (ip, boundary) {
        return Some(Closure::Fixed(Entry {
            ip: ip.value as u32,
            boundary: boundary.value as u32,
        }));
    }

    Some(Closure::Operands {
        ip: operand_index(ip)?,
        boundary: operand_index(boundary)?,
    })
}

/// Whether the statement always leaves by setting the instruction pointer or throwing.
fn statement_transfers(statement: &Statement) -> bool {
    match statement {
        Statement::ExpressionStatement(statement) => expression_transfers(&statement.expression),
        Statement::BlockStatement(block) => block.body.iter().any(statement_transfers),
        Statement::IfStatement(branch) => {
            statement_transfers(&branch.consequent)
                && branch.alternate.as_ref().is_some_and(statement_transfers)
        }
        Statement::ReturnStatement(statement) => statement
            .argument
            .as_ref()
            .is_some_and(expression_transfers),
        Statement::ThrowStatement(_) => true,
        _ => false,
    }
}

fn expression_transfers(expression: &Expression) -> bool {
    match expression {
        Expression::AssignmentExpression(assignment) => is_instruction_pointer(&assignment.left),
        Expression::CallExpression(call) => is_named(&call.callee, Role::Unwind.name()),
        Expression::SequenceExpression(sequence) => {
            sequence.expressions.iter().any(expression_transfers)
        }
        Expression::ConditionalExpression(branch) => {
            expression_transfers(&branch.consequent) && expression_transfers(&branch.alternate)
        }
        Expression::UnaryExpression(unary) => expression_transfers(&unary.argument),
        _ => false,
    }
}

/// The expressions a top-level statement always evaluates.
fn unconditional_expressions<'e, 'a>(statement: &'e Statement<'a>) -> &'e [Expression<'a>] {
    match statement {
        Statement::ExpressionStatement(statement) => comma_parts(&statement.expression),
        _ => &[],
    }
}

/// `REG[__opN__] = ...` gives N.
fn written_register(expression: &Expression) -> Option<usize> {
    let Expression::AssignmentExpression(assignment) = expression else {
        return None;
    };
    match &assignment.left {
        AssignmentTarget::ComputedMemberExpression(target)
            if is_named(&target.object, REGISTERS) =>
        {
            operand_index(&target.expression)
        }
        _ => None,
    }
}
