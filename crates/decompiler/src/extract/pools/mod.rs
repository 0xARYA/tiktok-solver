//! The string and number constant pools the handlers index into.

pub(super) mod bootstrap;
mod strings;

use oxc::ast::ast::*;

use crate::error::{Error, Result};
use crate::syntax::Script;
use bootstrap::Value;

pub use strings::StringPool;

pub fn strings(script: &Script, pool: &ArrayExpression) -> Result<StringPool> {
    let variable = pool.elements.iter().find_map(|element| match element {
        ArrayExpressionElement::Identifier(identifier) => script.symbol(identifier),
        _ => None,
    });
    let values = variable
        .map(|variable| {
            let scope = script.semantic.scoping().symbol_scope_id(variable);
            bootstrap::evaluate(script, scope, pool.span.start)
        })
        .unwrap_or_default();

    let entry = |element: &ArrayExpressionElement| match element {
        ArrayExpressionElement::StringLiteral(literal) => {
            literal.value.as_str().map(str::to_string)
        }
        ArrayExpressionElement::Identifier(identifier) => {
            match values.get(&script.symbol(identifier)?)? {
                Value::Text(text) => Some(text.clone()),
                _ => None,
            }
        }
        _ => None,
    };
    let entries: Option<Vec<String>> = pool.elements.iter().map(entry).collect();

    entries.map(StringPool::new).ok_or_else(|| {
        Error::Shape("string pool entry built by code outside the bootstrap subset".into())
    })
}

pub fn numbers(pool: &ArrayExpression) -> Result<Vec<f64>> {
    let number = |element: &ArrayExpressionElement| match element {
        ArrayExpressionElement::NumericLiteral(literal) => Some(literal.value),
        ArrayExpressionElement::UnaryExpression(unary) => match &unary.argument {
            Expression::NumericLiteral(literal)
                if unary.operator == UnaryOperator::UnaryNegation =>
            {
                Some(-literal.value)
            }
            _ => None,
        },
        _ => None,
    };
    let entries: Option<Vec<f64>> = pool.elements.iter().map(number).collect();

    entries.ok_or_else(|| Error::Shape("number pool entry that is not a number".into()))
}

#[cfg(test)]
mod tests {
    use oxc::allocator::Allocator;
    use oxc::ast::AstKind;
    use oxc::ast::ast::ArrayExpression;

    use super::{numbers, strings};
    use crate::syntax::Script;

    fn with_pool<T>(source: &str, read: impl Fn(&Script, &ArrayExpression) -> T) -> T {
        let allocator = Allocator::default();
        let script = Script::parse(&allocator, source).unwrap();

        let mut nodes = script.semantic.nodes().iter();
        let pool = nodes.find_map(|node| match node.kind() {
            AstKind::ArrayExpression(pool) => Some(pool),
            _ => None,
        });

        read(&script, pool.unwrap())
    }

    /// The pool's entry decrypted with itself, which is enough to tell it from another.
    fn first_string(source: &str) -> Option<String> {
        with_pool(source, |script, pool| {
            strings(script, pool).unwrap().decrypt(0, 0)
        })
    }

    #[test]
    fn a_number_pool_with_an_unknown_entry_is_refused() {
        let read = |source| with_pool(source, |_, pool| numbers(pool).ok());

        assert_eq!(read("p = [1, -2]"), Some(vec![1.0, -2.0]));
        assert_eq!(read("p = [1, !0, 3]"), None);
    }

    #[test]
    fn an_assignment_inside_a_declaration_runs_once() {
        let plain = first_string("var x = \"bcde\"; p = [x];");
        let nested = first_string("var x = \"abcde\"; var t = (x = x.slice(1)); p = [x];");
        assert_eq!(nested, plain);
    }

    #[test]
    fn what_changes_after_the_pool_is_made_does_not_count() {
        let plain = first_string("var x = \"aaaa\"; p = [x];");
        let changed = first_string("var x = \"aaaa\"; p = [x]; x = \"bbbb\";");
        assert_eq!(changed, plain);
    }
}
