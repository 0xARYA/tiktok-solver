//! Drops statements that do nothing: a `return` of nothing at the end of a function, and a
//! read of a variable or of `arguments[n]` whose value is not used.

use crate::syntax::{Edits, Script, is_named};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::syntax::scope::ScopeFlags;

use super::is_undefined;

pub fn drop_noops(script: &Script) -> Edits {
    let mut pass = Noops {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Noops<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Noops<'_, 'a> {
    /// A function that runs off its end returns `undefined` anyway.
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        if let Some(body) = &function.body
            && let Some(Statement::ReturnStatement(result)) = body.statements.last()
            && result.argument.as_ref().is_none_or(is_undefined)
        {
            self.edits.delete(result.span);
        }

        walk::walk_function(self, function, flags);
    }

    fn visit_expression_statement(&mut self, statement: &ExpressionStatement<'a>) {
        let is_idle_read = match &statement.expression {
            // A declared variable can be read without effect; a global might not exist.
            Expression::Identifier(variable) => self.script.symbol(variable).is_some(),
            Expression::ComputedMemberExpression(member) => {
                is_named(&member.object, "arguments") && member.expression.is_literal()
            }
            _ => false,
        };
        if is_idle_read {
            self.edits.delete(statement.span);
        }

        walk::walk_expression_statement(self, statement);
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::drop_noops;

    #[test]
    fn drops_a_final_return_of_nothing_and_an_unused_argument_read() {
        let program =
            "function f(a) { arguments[1]; if (a) return undefined; g(); return void 0; }";
        let expected = "function f(a) {  if (a) return undefined; g();  }";
        assert_eq!(once(program, drop_noops), expected);
    }
}
