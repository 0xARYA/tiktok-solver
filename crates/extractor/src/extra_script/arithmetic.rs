//! Takes a function that only calculates apart into [`Step`]s.

use std::collections::HashMap;

use decompiler::Script;
use oxc::ast::ast::*;
use oxc::semantic::SymbolId;
use signer::{Operand, Operation, Step};

/// Nothing for a function that does more than calculate with its first argument.
pub fn steps(script: &Script, function: &Function) -> Option<Vec<Step>> {
    let mut calculation = Calculation {
        script,
        variables: HashMap::new(),
        steps: Vec::new(),
    };

    if let Some(seed) = function.params.items.first() {
        let name = seed.pattern.get_binding_identifier()?;
        calculation
            .variables
            .insert(name.symbol_id(), Operand::Seed);
    }

    for statement in &function.body.as_ref()?.statements {
        match statement {
            Statement::VariableDeclaration(declaration) => {
                for variable in &declaration.declarations {
                    let value = calculation.read(variable.init.as_ref()?)?;
                    let name = variable.id.get_binding_identifier()?;
                    calculation.variables.insert(name.symbol_id(), value);
                }
            }

            Statement::ReturnStatement(result) => {
                let result = calculation.read(result.argument.as_ref()?)?;
                let last = calculation.steps.len().checked_sub(1)?;
                return (result == Operand::Step(last)).then_some(calculation.steps);
            }

            _ => return None,
        }
    }

    None
}

struct Calculation<'s, 'a> {
    script: &'s Script<'a>,
    variables: HashMap<SymbolId, Operand>,
    steps: Vec<Step>,
}

impl Calculation<'_, '_> {
    fn read(&mut self, expression: &Expression) -> Option<Operand> {
        match expression.without_parentheses() {
            Expression::NumericLiteral(literal) => Some(Operand::Number(literal.value as u32)),

            Expression::Identifier(name) => {
                let symbol = self.script.symbol(name)?;
                self.variables.get(&symbol).copied()
            }

            Expression::ComputedMemberExpression(member) => {
                let is_seed = member.object.is_specific_id("arguments")
                    && member.expression.is_number_value(0.0);
                is_seed.then_some(Operand::Seed)
            }

            Expression::BinaryExpression(binary) => {
                let left = self.read(&binary.left)?;
                let right = self.read(&binary.right)?;

                let operation = match binary.operator {
                    BinaryOperator::BitwiseXOR => Operation::Xor,
                    BinaryOperator::BitwiseOR => Operation::Or,
                    BinaryOperator::Addition => Operation::Add,
                    BinaryOperator::ShiftLeft => Operation::ShiftLeft,
                    // Makes a number unsigned, as they all are here.
                    BinaryOperator::ShiftRightZeroFill if right == Operand::Number(0) => {
                        return Some(left);
                    }
                    BinaryOperator::ShiftRightZeroFill => Operation::ShiftRight,
                    _ => return None,
                };
                Some(self.push(operation, left, right))
            }

            Expression::CallExpression(call)
                if call.callee.is_specific_member_access("Math", "imul") =>
            {
                let [left, right] = call.arguments.as_slice() else {
                    return None;
                };
                let left = self.read(left.as_expression()?)?;
                let right = self.read(right.as_expression()?)?;
                Some(self.push(Operation::Multiply, left, right))
            }

            _ => None,
        }
    }

    fn push(&mut self, operation: Operation, left: Operand, right: Operand) -> Operand {
        self.steps.push(Step {
            operation,
            left,
            right,
        });
        Operand::Step(self.steps.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use oxc::allocator::Allocator;

    use super::*;

    fn steps_of(source: &str) -> Option<Vec<Step>> {
        let allocator = Allocator::default();
        let script = Script::parse(&allocator, source).unwrap();
        let Statement::FunctionDeclaration(function) = &script.semantic.nodes().program().body[0]
        else {
            panic!("not a function");
        };

        steps(&script, function)
    }

    #[test]
    fn numbers_the_steps_in_the_order_they_run() {
        let source = "function proof() {
            var mixed = (5 ^ arguments[0]) >>> 0;
            return (Math.imul(mixed, 3) | mixed >>> 7) >>> 0;
        }";
        let step = |operation, left, right| Step {
            operation,
            left,
            right,
        };

        let expected = [
            step(Operation::Xor, Operand::Number(5), Operand::Seed),
            step(Operation::Multiply, Operand::Step(0), Operand::Number(3)),
            step(Operation::ShiftRight, Operand::Step(0), Operand::Number(7)),
            step(Operation::Or, Operand::Step(1), Operand::Step(2)),
        ];
        assert_eq!(steps_of(source).unwrap(), expected);
    }

    #[test]
    fn refuses_what_it_cannot_calculate() {
        assert_eq!(steps_of("function proof(seed) { return seed / 3; }"), None);
    }
}
