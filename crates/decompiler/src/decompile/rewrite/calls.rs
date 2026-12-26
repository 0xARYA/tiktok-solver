//! Writes `f.call(undefined, a, b)` as `f(a, b)` and `o.m.call(o, a)` as `o.m(a)`.
//!
//! The bytecode calls every function through `.call`. A direct call passes the same receiver
//! when the callee is a plain variable called with `undefined`, or a method called on the
//! variable it was read from.

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use super::is_undefined;

pub fn bare_calls(script: &Script) -> Edits {
    let mut pass = BareCalls {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct BareCalls<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for BareCalls<'_, 'a> {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::StaticMemberExpression(callee) = &call.callee
            && callee.property.name == "call"
            && let [receiver, arguments @ ..] = call.arguments.as_slice()
            && let Some(receiver) = receiver.as_expression()
            && passes_the_same_receiver(&callee.object, receiver)
        {
            let after_callee = callee.object.span().end;
            let kept_from = match arguments.first() {
                Some(first) => self.after_comma(receiver.span().end, first.span().start),
                None => call.span.end - 1,
            };
            self.edits.replace(Span::new(after_callee, kept_from), "(");
        }

        walk::walk_call_expression(self, call);
    }
}

impl BareCalls<'_, '_> {
    /// Where the argument starts whose comma lies between the two positions. An argument that is
    /// a list has parentheses of its own, which its span leaves out.
    fn after_comma(&self, start: u32, end: u32) -> u32 {
        let between = self.script.text(Span::new(start, end));
        let parentheses = between.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        end - parentheses.len() as u32
    }
}

/// Whether calling `callee(...)` directly gives it the receiver that `callee.call(receiver, ...)` names:
/// `undefined` for a plain variable, or the variable a method is read from.
fn passes_the_same_receiver(callee: &Expression, receiver: &Expression) -> bool {
    match callee {
        // Called by its bare name, `eval` would see the variables around it.
        Expression::Identifier(function) => function.name != "eval" && is_undefined(receiver),
        Expression::StaticMemberExpression(method) => match (&method.object, receiver) {
            (Expression::Identifier(object), Expression::Identifier(receiver)) => {
                object.name == receiver.name
            }
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::bare_calls;

    #[test]
    fn drops_a_receiver_a_direct_call_passes_anyway() {
        let program =
            "x = f.call(undefined, a, g.call(void 0)); y = o.m.call(o, a, b); z = o.m.call(o);";
        let expected = "x = f(a, g()); y = o.m(a, b); z = o.m();";
        assert_eq!(once(program, bare_calls), expected);
    }

    #[test]
    fn keeps_the_parentheses_of_a_first_argument_that_is_a_list() {
        assert_eq!(
            once("x = f.call(void 0, (a = 1, b), c);", bare_calls),
            "x = f((a = 1, b), c);"
        );
    }

    #[test]
    fn keeps_calls_that_pass_a_receiver_or_go_through_an_object() {
        let program = "x = f.call(o, a); y = o.f.call(undefined, a); z = o.f.call(p, a);";
        assert_eq!(once(program, bare_calls), program);
    }
}
