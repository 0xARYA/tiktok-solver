use super::Printer;
use super::names::{is_plain_global, property_name};
use crate::decompile::ir::{CAUGHT, Expr};
use crate::decompile::runtime::LOOKUP;
use crate::decompile::scope::closure;
use crate::disassemble::function_label;
use crate::syntax::string_literal;

impl Printer<'_> {
    pub fn expression(&self, expression: &Expr) -> String {
        match expression {
            Expr::Register(register) => self.registers.name(*register),
            Expr::Literal(text) | Expr::Opaque(text) => text.clone(),
            Expr::Caught => CAUGHT.to_string(),
            Expr::Global(name) if is_plain_global(name) => name.clone(),
            Expr::Global(name) => format!("{LOOKUP}({})", string_literal(name)),
            Expr::Unary(operator, operand) => format!("{operator}{}", self.operand(operand)),
            Expr::Binary(operator, left, right) | Expr::Logical(operator, left, right) => {
                format!("{} {operator} {}", self.operand(left), self.operand(right))
            }
            Expr::Conditional(test, then, otherwise) => format!(
                "{} ? {} : {}",
                self.operand(test),
                self.operand(then),
                self.operand(otherwise)
            ),
            Expr::Member(object, key) => self.member(object, key),
            Expr::Call {
                callee,
                receiver,
                arguments,
            } => self.call(callee, receiver, arguments),
            Expr::Apply {
                callee,
                receiver,
                list,
            } => format!(
                "{}.apply({}, {})",
                self.operand(callee),
                self.expression(receiver),
                self.expression(list)
            ),
            Expr::New {
                constructor,
                arguments,
            } => format!(
                "new {}({})",
                self.operand(constructor),
                self.list(arguments)
            ),
            Expr::Method {
                object,
                key,
                arguments,
            } => format!("{}({})", self.member(object, key), self.list(arguments)),
            Expr::Closure(entry) if self.repeated_closures.contains(entry) => closure(*entry),
            Expr::Closure(entry) => function_label(*entry),
            Expr::Object(properties) => self.object(properties),
            Expr::Array(elements) => format!("[{}]", self.list(elements)),
            Expr::Helper(name, arguments) => format!("{name}({})", self.list(arguments)),
            Expr::Append(array, element) => {
                format!("{}.push({})", self.operand(array), self.expression(element))
            }
            Expr::NewBox(initial) => format!("{{ v: {} }}", self.expression(initial)),
            Expr::PostUpdate(operator, place) => format!("{}{operator}", self.operand(place)),
        }
    }

    /// Keys that are identifiers are written as names. `__proto__` written that way would set the prototype.
    fn object(&self, properties: &[(Expr, Expr)]) -> String {
        let property = |(key, value): &(Expr, Expr)| {
            let value = self.expression(value);
            match property_name(key).filter(|name| *name != "__proto__") {
                Some(name) => format!("{name}: {value}"),
                None => format!("[{}]: {value}", self.expression(key)),
            }
        };
        let properties: Vec<String> = properties.iter().map(property).collect();
        format!("{{ {} }}", properties.join(", "))
    }

    fn list(&self, expressions: &[Expr]) -> String {
        expressions
            .iter()
            .map(|expression| self.expression(expression))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The expression in parentheses, unless it is a bare name. The output is parsed and
    /// printed again by oxc, which drops every pair that is not needed.
    fn operand(&self, expression: &Expr) -> String {
        let text = self.expression(expression);
        if matches!(expression, Expr::Register(_) | Expr::Caught) {
            text
        } else {
            format!("({text})")
        }
    }

    fn member(&self, object: &Expr, key: &Expr) -> String {
        let object = self.operand(object);
        match property_name(key) {
            Some(name) => format!("{object}.{name}"),
            None => format!("{object}[{}]", self.expression(key)),
        }
    }

    /// `callee.call(receiver, ...)`, written as a plain or method call where that means the same.
    fn call(&self, callee: &Expr, receiver: &Expr, arguments: &[Expr]) -> String {
        // Naming the receiver once instead of twice changes nothing when it is a variable or a constant.
        let is_repeatable = matches!(
            receiver,
            Expr::Register(_) | Expr::Global(_) | Expr::Opaque(_) | Expr::Literal(_)
        );
        let is_method =
            matches!(callee, Expr::Member(object, _) if **object == *receiver && is_repeatable);
        // `a.b(x)` would pass `a` as `this`, so a bare call is only right for a callee that is a plain variable.
        let is_bare = *receiver == Expr::undefined() && matches!(callee, Expr::Register(_));

        let callee = self.operand(callee);
        let arguments = self.list(arguments);
        if is_bare || is_method {
            return format!("{callee}({arguments})");
        }

        let receiver = self.expression(receiver);
        let separator = if arguments.is_empty() { "" } else { ", " };
        format!("{callee}.call({receiver}{separator}{arguments})")
    }
}
