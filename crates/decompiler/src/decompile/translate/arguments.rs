use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::disassemble::Value;
use crate::lift::Machine;
use crate::syntax::string_literal;

use crate::decompile::ir::Expr;
use crate::decompile::scope::Scope;

/// Turns operands into expressions for one function, recording which boxed registers it names.
pub struct Arguments<'a> {
    pub machine: &'a Machine,
    pub scope: Scope<'a>,
    /// The variables of the function's own boxed registers named so far.
    pub boxes: RefCell<BTreeSet<String>>,
}

impl Arguments<'_> {
    /// An unboxed register stays a register; a boxed one is read through its box.
    pub fn expression(&self, value: Value) -> Option<Expr> {
        Some(match value {
            Value::Register(register) if self.scope.is_boxed(register) => {
                Expr::Opaque(format!("{}.v", self.variable(register)))
            }
            Value::Register(register) => Expr::Register(register),
            Value::Address(number) | Value::Integer(number) => Expr::Literal(number.to_string()),
            Value::Number(number) => Expr::Literal(number.to_string()),
            Value::String(text) => Expr::Literal(string_literal(&text)),
            Value::Literal(text) => Expr::Literal(text),
            Value::Global(name) => Expr::Global(name),
            Value::Source(_) | Value::Discard => return None,
        })
    }

    /// The variable holding the register itself, box and all.
    pub fn variable(&self, register: u32) -> String {
        let variable = self.scope.variable(register);
        if self.scope.is_boxed(register) {
            self.boxes.borrow_mut().insert(variable.clone());
        }
        variable
    }
}
