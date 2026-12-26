//! Breaks lines that are too long at their `&&`, `||` and `?:` operators.
//!
//! The code generator writes every statement on one line. A long condition reads better with
//! one operand per line, the operator leading.

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use super::line_start;

/// Each round breaks the outermost chain of a long line; what is nested in it follows.
pub const ROUNDS: usize = 4;

const MAX_LINE: usize = 110;
/// An expression shorter than this is not what makes its line long.
const WORTH_BREAKING: usize = 60;
const INDENT: &str = "  ";

pub fn wrap_long_lines(script: &Script) -> Edits {
    let mut pass = Wrapping {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Wrapping<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Wrapping<'_, 'a> {
    fn visit_logical_expression(&mut self, chain: &LogicalExpression<'a>) {
        let Some(line_break) = self.line_break(chain.span) else {
            return walk::walk_logical_expression(self, chain);
        };

        // `a || b || c` nests to the left: every link of the same operator gets its own line.
        let mut link = chain;
        loop {
            let operator = link.operator.as_str();
            self.break_before(operator, link.left.span(), link.right.span(), &line_break);
            match &link.left {
                Expression::LogicalExpression(left) if left.operator == chain.operator => {
                    link = left;
                }
                _ => break,
            }
        }
    }

    fn visit_conditional_expression(&mut self, choice: &ConditionalExpression<'a>) {
        let Some(line_break) = self.line_break(choice.span) else {
            return walk::walk_conditional_expression(self, choice);
        };

        let consequent = choice.consequent.span();
        self.break_before("?", choice.test.span(), consequent, &line_break);
        self.break_before(":", consequent, choice.alternate.span(), &line_break);
    }
}

impl Wrapping<'_, '_> {
    /// A newline and the indentation after it, when the expression should be broken: it sits
    /// on one line, that line is too long, and the expression is a large part of it.
    fn line_break(&self, expression: Span) -> Option<String> {
        let source = self.script.source;
        let line = source[line_start(source, expression.start as usize)..]
            .lines()
            .next()?;

        let text = self.script.text(expression);
        let should_break =
            !text.contains('\n') && line.len() > MAX_LINE && text.len() >= WORTH_BREAKING;
        let indentation = &line[..line.len() - line.trim_start().len()];
        should_break.then(|| format!("\n{indentation}{INDENT}"))
    }

    /// Starts a new line at `operator`, which stands between the two operands.
    fn break_before(&mut self, operator: &str, left: Span, right: Span, line_break: &str) {
        let between = self.script.text(Span::new(left.end, right.start));
        if let Some(space) = between.find(&format!(" {operator}")) {
            let space = left.end + space as u32;
            self.edits.replace(Span::new(space, space + 1), line_break);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::syntax::rewrite;

    use super::{ROUNDS, wrap_long_lines};

    #[test]
    fn breaks_a_long_chain_at_its_operators() {
        let program = "  if (first.condition.that.is.long || second.condition.that.is.long || third.condition.that.is.long.too || fourth.one) {\n    go();\n  }\n";
        let expected = "  if (first.condition.that.is.long\n    || second.condition.that.is.long\n    || third.condition.that.is.long.too\n    || fourth.one) {\n    go();\n  }\n";
        assert_eq!(rewrite(program, wrap_long_lines, ROUNDS).unwrap(), expected);
    }

    #[test]
    fn breaks_a_long_choice_before_each_outcome() {
        let program = "x = some.rather.long.condition.to.test(some, values) ? the.first.outcome.when.it.holds(a, b) : the.second.outcome.otherwise(c);\n";
        let expected = "x = some.rather.long.condition.to.test(some, values)\n  ? the.first.outcome.when.it.holds(a, b)\n  : the.second.outcome.otherwise(c);\n";
        assert_eq!(rewrite(program, wrap_long_lines, ROUNDS).unwrap(), expected);
    }
}
