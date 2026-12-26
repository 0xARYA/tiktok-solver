//! Reads the table that gives every field of the extra script's report its number.

use std::collections::HashMap;

use decompiler::Script;
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::SymbolId;
use signer::{Field, Numbering};

/// The multiplier of the hash the names go through.
const HASH_PRIME: f64 = 16_777_619.0;
/// The report has more sections than any other object of numbered fields has objects in it.
const FEWEST_SECTIONS: usize = 8;

pub fn read(script: &Script) -> Option<Numbering> {
    let mut nodes = script.semantic.nodes().iter();
    let salt = nodes.find_map(|node| match node.kind() {
        AstKind::BinaryExpression(binary) => salt(binary),
        _ => None,
    })?;

    let mut nodes = script.semantic.nodes().iter();
    let fields = nodes.find_map(|node| {
        let AstKind::AssignmentExpression(assignment) = node.kind() else {
            return None;
        };
        let fields = Table::new(script).read(&assignment.right)?;
        let sections = fields.iter().filter(|field| !field.fields.is_empty());
        (sections.count() >= FEWEST_SECTIONS).then_some(fields)
    })?;

    Some(Numbering { salt, fields })
}

/// `salt ^ hash ^ 16777619 * sum >>> 0`
fn salt(binary: &BinaryExpression) -> Option<u32> {
    let is_xor = |binary: &BinaryExpression| binary.operator == BinaryOperator::BitwiseXOR;
    let Expression::BinaryExpression(left) = binary.left.without_parentheses() else {
        return None;
    };
    let Expression::NumericLiteral(salt) = left.left.without_parentheses() else {
        return None;
    };
    let Expression::BinaryExpression(shift) = binary.right.without_parentheses() else {
        return None;
    };
    let Expression::BinaryExpression(product) = shift.left.without_parentheses() else {
        return None;
    };

    let is_hash = is_xor(binary) && is_xor(left) && product.left.is_number_value(HASH_PRIME);
    is_hash.then_some(salt.value as u32)
}

/// Evaluates how a script puts a table together: an object literal, to which it may add one field at a time.
struct Table<'s, 'a> {
    script: &'s Script<'a>,
    variables: HashMap<SymbolId, Vec<Field>>,
}

impl<'s, 'a> Table<'s, 'a> {
    fn new(script: &'s Script<'a>) -> Self {
        Self {
            script,
            variables: HashMap::new(),
        }
    }

    fn read(&mut self, expression: &Expression) -> Option<Vec<Field>> {
        match expression.without_parentheses() {
            Expression::ObjectExpression(object) => object
                .properties
                .iter()
                .map(|property| {
                    let property = property.as_property()?;
                    let name_hash = property
                        .key
                        .static_name()
                        .and_then(|name| parse_hash(name.as_str()?));
                    self.field(Some(name_hash?), &property.value)
                })
                .collect(),

            // `define(table, "hash", number)`
            Expression::CallExpression(call) => {
                let [table, name, value] = call.arguments.as_slice() else {
                    return None;
                };
                let name_hash = match name.as_expression()?.without_parentheses() {
                    Expression::StringLiteral(name) => Some(parse_hash(name.value.as_str()?)?),
                    Expression::NumericLiteral(name) => Some(parse_hash(&name.value.to_string())?),
                    _ => None,
                };
                let table = table.as_expression()?;
                let mut fields = self.read(table)?;
                fields.push(self.field(name_hash, value.as_expression()?)?);

                if let Some(symbol) = self.variable(table) {
                    self.variables.insert(symbol, fields.clone());
                }
                Some(fields)
            }

            Expression::SequenceExpression(sequence) => {
                let mut last = None;
                for expression in &sequence.expressions {
                    last = Some(self.read(expression)?);
                }
                last
            }

            Expression::AssignmentExpression(assignment) => {
                let AssignmentTarget::AssignmentTargetIdentifier(name) = &assignment.left else {
                    return None;
                };
                let symbol = self.script.symbol(name)?;
                let fields = self.read(&assignment.right)?;
                self.variables.insert(symbol, fields.clone());
                Some(fields)
            }

            Expression::Identifier(name) => {
                let symbol = self.script.symbol(name)?;
                self.variables.get(&symbol).cloned()
            }

            _ => None,
        }
    }

    /// `number`, or `[number, table]` for an object.
    fn field(&mut self, name_hash: Option<u32>, value: &Expression) -> Option<Field> {
        let (number, fields) = match value.without_parentheses() {
            Expression::NumericLiteral(number) => (number, Vec::new()),
            Expression::ArrayExpression(pair) => {
                let [number, table] = pair.elements.as_slice() else {
                    return None;
                };
                let Expression::NumericLiteral(number) = number.as_expression()? else {
                    return None;
                };
                (number, self.read(table.as_expression()?)?)
            }
            _ => return None,
        };

        Some(Field {
            name_hash,
            number: number.value as u32,
            fields,
        })
    }

    /// The variable a call, or a call around that one, adds a field to.
    fn variable(&self, table: &Expression) -> Option<SymbolId> {
        match table.without_parentheses() {
            Expression::Identifier(name) => self.script.symbol(name),
            Expression::CallExpression(call) => {
                self.variable(call.arguments.first()?.as_expression()?)
            }
            _ => None,
        }
    }
}

fn parse_hash(name: &str) -> Option<u32> {
    (name.len() == 8)
        .then(|| u32::from_str_radix(name, 16).ok())
        .flatten()
}
