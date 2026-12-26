//! Writes the minifier's `!0`, `!1` and `void 0` as `true`, `false` and `undefined`.

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};

pub fn spell_out_literals(script: &Script) -> Edits {
    let mut pass = Spelling {
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Spelling {
    edits: Edits,
}

impl<'a> Visit<'a> for Spelling {
    fn visit_unary_expression(&mut self, unary: &UnaryExpression<'a>) {
        let plain = match unary.operator {
            UnaryOperator::LogicalNot if unary.argument.is_number_0() => "true",
            UnaryOperator::LogicalNot if unary.argument.is_number_value(1.0) => "false",
            UnaryOperator::Void if unary.argument.is_number_0() => "undefined",
            _ => return walk::walk_unary_expression(self, unary),
        };
        self.edits.replace(unary.span, plain);
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::spell_out_literals;

    #[test]
    fn spells_out_minified_booleans_and_undefined() {
        let program = "x = !0, y = !1, z = void 0 === w, v = !!0, u = !x;";
        let expected = "x = true, y = false, z = undefined === w, v = !true, u = !x;";
        assert_eq!(once(program, spell_out_literals), expected);
    }
}
