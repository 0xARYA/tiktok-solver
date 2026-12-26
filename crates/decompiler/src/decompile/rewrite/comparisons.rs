//! Puts the constant of a comparison on the right: `"undefined" == typeof x` reads
//! `typeof x == "undefined"`, and `0 < n` reads `n > 0`.

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::GetSpan;

/// Comparisons nest, and one pass turns only the outermost of each nest.
pub const ROUNDS: usize = 3;

pub fn constants_on_the_right(script: &Script) -> Edits {
    let mut pass = Comparisons {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Comparisons<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Comparisons<'_, 'a> {
    fn visit_binary_expression(&mut self, comparison: &BinaryExpression<'a>) {
        if let Some(operator) = turned(comparison.operator)
            && is_constant(&comparison.left)
            && stands_alone(&comparison.right)
        {
            let constant = self.script.text(comparison.left.span());
            let other = self.script.text(comparison.right.span());
            self.edits.replace(
                comparison.span,
                format!("{other} {} {constant}", operator.as_str()),
            );
        } else {
            walk::walk_binary_expression(self, comparison);
        }
    }
}

/// The operator that compares the same two values the other way round.
fn turned(operator: BinaryOperator) -> Option<BinaryOperator> {
    if operator.is_equality() {
        Some(operator)
    } else {
        operator.compare_inverse_operator()
    }
}

/// A literal, a negative number or `undefined`: evaluating it first or second is the same.
fn is_constant(expression: &Expression) -> bool {
    match expression {
        Expression::UnaryExpression(unary) => {
            unary.operator == UnaryOperator::UnaryNegation && unary.argument.is_literal()
        }
        expression => expression.is_literal() || expression.is_undefined(),
    }
}

/// An operand that binds tighter than any comparison, so it needs no parentheses on either side.
/// A constant on both sides is left alone.
fn stands_alone(expression: &Expression) -> bool {
    let binds_tightly = matches!(
        expression,
        Expression::Identifier(_)
            | Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_)
            | Expression::CallExpression(_)
            | Expression::UnaryExpression(_)
            | Expression::ThisExpression(_)
    );
    binds_tightly && !is_constant(expression)
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::constants_on_the_right;

    #[test]
    fn puts_the_constant_on_the_right() {
        let program =
            r#"a = "undefined" == typeof x; b = 0 < n.length; c = undefined !== r13 ? 1 : 2;"#;
        let expected =
            r#"a = typeof x == "undefined"; b = n.length > 0; c = r13 !== undefined ? 1 : 2;"#;
        assert_eq!(once(program, constants_on_the_right), expected);
    }

    #[test]
    fn leaves_an_operand_that_would_need_parentheses() {
        let program = "a = 1 == (x ? y : z); b = 2 < x + 1; c = x == 3;";
        assert_eq!(once(program, constants_on_the_right), program);
    }
}
