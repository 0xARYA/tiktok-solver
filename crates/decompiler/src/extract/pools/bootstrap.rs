use std::collections::HashMap;

use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::{ScopeId, SymbolId};
use oxc::span::GetSpan;

use crate::syntax::{Script, binding_symbol};

#[derive(Clone)]
pub enum Value {
    Text(String),
    Number(f64),
    Boolean(bool),
}

impl Value {
    fn is_truthy(&self) -> bool {
        match self {
            Value::Text(text) => !text.is_empty(),
            Value::Number(number) => *number != 0.0 && !number.is_nan(),
            Value::Boolean(boolean) => *boolean,
        }
    }
}

/// Evaluates the load-time string shuffling done on variables of one scope, as far as the position `until`.
///
/// The bundle builds some pool entries with guarded runs of `slice` and concatenation
/// spread over nested IIFEs, each run executing once in source order.
pub fn evaluate(script: &Script, scope: ScopeId, until: u32) -> HashMap<SymbolId, Value> {
    let mut bootstrap = Bootstrap {
        script,
        scope,
        until,
        values: HashMap::new(),
    };
    bootstrap.visit_program(script.program);

    bootstrap.values
}

struct Bootstrap<'s, 'a> {
    script: &'s Script<'a>,
    scope: ScopeId,
    until: u32,
    values: HashMap<SymbolId, Value>,
}

impl<'a> Bootstrap<'_, 'a> {
    fn is_tracked(&self, symbol: SymbolId) -> bool {
        self.script.semantic.scoping().symbol_scope_id(symbol) == self.scope
    }

    fn tracked(&self, identifier: &IdentifierReference) -> Option<SymbolId> {
        self.script
            .symbol(identifier)
            .filter(|symbol| self.is_tracked(*symbol))
    }

    fn assign(&mut self, symbol: SymbolId, assignment: &AssignmentExpression<'a>) -> Option<Value> {
        let value = self.assigned_value(symbol, assignment);
        match &value {
            Some(value) => self.values.insert(symbol, value.clone()),
            None => self.values.remove(&symbol),
        };

        value
    }

    fn assigned_value(
        &mut self,
        symbol: SymbolId,
        assignment: &AssignmentExpression<'a>,
    ) -> Option<Value> {
        let right = self.evaluate(&assignment.right)?;
        match assignment.operator {
            AssignmentOperator::Assign => Some(right),
            AssignmentOperator::Addition => add(self.values.get(&symbol)?, &right),
            _ => None,
        }
    }

    /// Like `evaluate`, but an expression that turns out to be too much for it has no effect.
    fn evaluate_or_undo(&mut self, expression: &Expression<'a>) -> Option<Value> {
        let before = self.values.clone();
        let value = self.evaluate(expression);
        if value.is_none() {
            self.values = before;
        }

        value
    }

    fn evaluate(&mut self, expression: &Expression<'a>) -> Option<Value> {
        match expression {
            Expression::StringLiteral(literal) => {
                let text = literal.value.as_str()?;
                Some(Value::Text(text.to_string()))
            }
            Expression::NumericLiteral(literal) => Some(Value::Number(literal.value)),
            Expression::BooleanLiteral(literal) => Some(Value::Boolean(literal.value)),
            Expression::Identifier(identifier) => {
                self.values.get(&self.tracked(identifier)?).cloned()
            }

            Expression::UnaryExpression(unary) => self.evaluate_unary(unary),
            Expression::BinaryExpression(binary) => self.evaluate_binary(binary),
            Expression::SequenceExpression(sequence) => {
                let values: Option<Vec<Value>> = sequence
                    .expressions
                    .iter()
                    .map(|expression| self.evaluate(expression))
                    .collect();
                values?.pop()
            }

            Expression::AssignmentExpression(assignment) => match &assignment.left {
                AssignmentTarget::AssignmentTargetIdentifier(target) => {
                    let symbol = self.tracked(target)?;
                    self.assign(symbol, assignment)
                }
                _ => None,
            },

            Expression::StaticMemberExpression(member) if member.property.name == "length" => {
                match self.evaluate(&member.object)? {
                    Value::Text(text) => Some(Value::Number(text.chars().count() as f64)),
                    _ => None,
                }
            }

            Expression::CallExpression(call) => self.evaluate_slice(call),
            _ => None,
        }
    }

    fn evaluate_unary(&mut self, unary: &UnaryExpression<'a>) -> Option<Value> {
        let argument = self.evaluate(&unary.argument)?;
        match (unary.operator, argument) {
            (UnaryOperator::UnaryNegation, Value::Number(number)) => Some(Value::Number(-number)),
            (UnaryOperator::LogicalNot, value) => Some(Value::Boolean(!value.is_truthy())),
            _ => None,
        }
    }

    fn evaluate_binary(&mut self, binary: &BinaryExpression<'a>) -> Option<Value> {
        let left = self.evaluate(&binary.left)?;
        let right = self.evaluate(&binary.right)?;
        match (binary.operator, &left, &right) {
            (BinaryOperator::Addition, ..) => add(&left, &right),
            (BinaryOperator::Subtraction, Value::Number(left), Value::Number(right)) => {
                Some(Value::Number(left - right))
            }
            _ => None,
        }
    }

    /// `text.slice(start[, end])`
    fn evaluate_slice(&mut self, call: &CallExpression<'a>) -> Option<Value> {
        let Expression::StaticMemberExpression(callee) = &call.callee else {
            return None;
        };
        if callee.property.name != "slice" {
            return None;
        }
        let Value::Text(text) = self.evaluate(&callee.object)? else {
            return None;
        };

        let start = self.evaluate_bound(call.arguments.first()?)?;
        let end = match call.arguments.get(1) {
            Some(bound) => Some(self.evaluate_bound(bound)?),
            None => None,
        };
        Some(Value::Text(slice(&text, start, end)))
    }

    fn evaluate_bound(&mut self, argument: &Argument<'a>) -> Option<f64> {
        match self.evaluate(argument.as_expression()?)? {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }
}

/// What was evaluated is not visited again, or its assignments would run twice.
impl<'a> Visit<'a> for Bootstrap<'_, 'a> {
    fn visit_statement(&mut self, statement: &Statement<'a>) {
        if statement.span().start < self.until {
            walk::walk_statement(self, statement);
        }
    }

    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        let Some(init) = &declarator.init else {
            return;
        };
        let Some(value) = self.evaluate_or_undo(init) else {
            return self.visit_expression(init);
        };

        if let Some(symbol) = binding_symbol(&declarator.id)
            && self.is_tracked(symbol)
        {
            self.values.insert(symbol, value);
        }
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left
            && let Some(symbol) = self.tracked(target)
        {
            self.assign(symbol, assignment);
        } else {
            walk::walk_assignment_expression(self, assignment);
        }
    }

    /// A guard known to be false skips the run it protects.
    fn visit_logical_expression(&mut self, logical: &LogicalExpression<'a>) {
        let guard = self.evaluate_or_undo(&logical.left);
        if guard.is_none() {
            self.visit_expression(&logical.left);
        }

        let guard_fails = logical.operator == LogicalOperator::And
            && guard.is_some_and(|guard| !guard.is_truthy());
        if !guard_fails {
            self.visit_expression(&logical.right);
        }
    }
}

fn add(left: &Value, right: &Value) -> Option<Value> {
    match (left, right) {
        (Value::Text(left), Value::Text(right)) => Some(Value::Text(format!("{left}{right}"))),
        (Value::Number(left), Value::Number(right)) => Some(Value::Number(left + right)),
        _ => None,
    }
}

/// `String.prototype.slice`: negative bounds count from the end.
fn slice(text: &str, start: f64, end: Option<f64>) -> String {
    let length = text.chars().count() as f64;
    let position = |bound: f64| {
        let from_start = if bound < 0.0 { length + bound } else { bound };
        from_start.clamp(0.0, length) as usize
    };

    let start = position(start);
    let end = position(end.unwrap_or(length));
    text.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}
