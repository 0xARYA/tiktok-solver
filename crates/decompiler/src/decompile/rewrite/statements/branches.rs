//! `if` statements: braces around both arms, the positive condition first, and `else if` chains.

use oxc::ast::ast::*;

use super::Unpack;

impl Unpack<'_, '_> {
    pub(super) fn branch(&self, branch: &IfStatement) -> Option<String> {
        self.chained(branch)
            .or_else(|| self.turned(branch))
            .or_else(|| self.with_braced_arms(branch))
    }

    /// `else { if (b) ... }` is `else if (b) ...`.
    fn chained(&self, branch: &IfStatement) -> Option<String> {
        let Some(Statement::BlockStatement(block)) = &branch.alternate else {
            return None;
        };
        let [only @ Statement::IfStatement(_)] = block.body.as_slice() else {
            return None;
        };

        let is_written_out = self.arm(&branch.consequent).is_none();
        is_written_out.then(|| {
            format!(
                "if ({}) {} else {}",
                self.text(&branch.test),
                self.text(&branch.consequent),
                self.text(only)
            )
        })
    }

    /// `if (!a) x; else y;` is `if (a) { y; } else { x; }`.
    fn turned(&self, branch: &IfStatement) -> Option<String> {
        let Expression::UnaryExpression(unary) = &branch.test else {
            return None;
        };
        let alternate = branch.alternate.as_ref()?;
        let is_chain = matches!(alternate, Statement::IfStatement(_));

        (unary.operator.is_not() && !is_chain).then(|| {
            format!(
                "if ({}) {} else {}",
                self.text(&unary.argument),
                self.arm_text(alternate),
                self.arm_text(&branch.consequent)
            )
        })
    }

    fn with_braced_arms(&self, branch: &IfStatement) -> Option<String> {
        let mut arms = std::iter::once(&branch.consequent).chain(&branch.alternate);
        if arms.all(|arm| self.arm(arm).is_none()) {
            return None;
        }

        let test = self.text(&branch.test);
        let consequent = self.arm_text(&branch.consequent);
        Some(match &branch.alternate {
            Some(alternate) => {
                let alternate = self.arm_text(alternate);
                format!("if ({test}) {consequent} else {alternate}")
            }
            None => format!("if ({test}) {consequent}"),
        })
    }

    fn arm_text(&self, statement: &Statement) -> String {
        self.arm(statement)
            .unwrap_or_else(|| self.text(statement).to_string())
    }

    /// The arm of an `if` written out, when it is not yet. An `else if` is in no statement list
    /// of its own, so it is written out from here.
    fn arm(&self, statement: &Statement) -> Option<String> {
        match statement {
            Statement::BlockStatement(_) => None,
            Statement::IfStatement(chained) => self.branch(chained),
            statement => Some(format!("{{ {} }}", self.text(statement))),
        }
    }
}
