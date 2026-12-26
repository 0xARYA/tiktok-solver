//! Writes `x = x + y` as `x += y`.

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::GetSpan;

use super::assignments::plain_assignment;

pub fn compound_assignments(script: &Script) -> Edits {
    let mut pass = Compound {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Compound<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Compound<'_, 'a> {
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        let Some((operator, operand)) = self.update_of_itself(assignment) else {
            return walk::walk_assignment_expression(self, assignment);
        };

        let target = self.script.text(assignment.left.span());
        let operand = self.script.text(operand.span());
        self.edits.replace(
            assignment.span,
            format!("{target} {} {operand}", operator.as_str()),
        );
    }
}

impl Compound<'_, '_> {
    /// `x = x + operand`, for a variable `x`: the operator `+=` and the operand.
    fn update_of_itself<'e, 'a>(
        &self,
        assignment: &'e AssignmentExpression<'a>,
    ) -> Option<(AssignmentOperator, &'e Expression<'a>)> {
        let (variable, value) = plain_assignment(self.script, assignment)?;
        let Expression::BinaryExpression(update) = value else {
            return None;
        };
        let Expression::Identifier(read) = &update.left else {
            return None;
        };

        // A list on the right would need the parentheses its span leaves out.
        let is_list = matches!(update.right, Expression::SequenceExpression(_));
        if is_list || self.script.symbol(read) != Some(variable) {
            return None;
        }
        Some((update.operator.to_assignment_operator()?, &update.right))
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::compound_assignments;

    #[test]
    fn writes_an_update_of_a_variable_as_a_compound_assignment() {
        let program =
            "function f() { var a, b; a = a + g(b); b = b >>> 3; a = b + a; a.x = a.x + 1; }";
        let expected = "function f() { var a, b; a += g(b); b >>>= 3; a = b + a; a.x = a.x + 1; }";
        assert_eq!(once(program, compound_assignments), expected);
    }
}
