//! Writes `return value` where a native body routes its result through the return register.
//!
//! A handler stores its result in the register and returns; the rewritten body then says
//! `r4 = value; return r4;` or `return r4 = value, r4;`.

use crate::lift::registers;
use crate::syntax::{Edits, Script, binding_name, binding_symbol};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::SymbolId;
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

use super::assignments::plain_assignment;

pub fn plain_returns(script: &Script) -> Edits {
    let mut pass = Returns {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Returns<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Returns<'_, 'a> {
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        if let Some(body) = &function.body
            && let Some(register) = return_register(body)
        {
            let mut own = OwnReturns {
                script: self.script,
                register,
                edits: Edits::default(),
                can_be_read_later: false,
            };
            own.stores_before_returns(&body.statements);
            own.visit_function_body(body);

            if !own.can_be_read_later {
                self.edits.extend(own.edits);
            }
        }

        walk::walk_function(self, function, flags);
    }
}

/// The variable a native body keeps its result in.
fn return_register(body: &FunctionBody) -> Option<SymbolId> {
    let name = format!("r{}", registers::RETURN);
    body.statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::VariableDeclaration(declaration) => Some(&declaration.declarations),
            _ => None,
        })
        .flatten()
        .find(|declarator| binding_name(&declarator.id) == Some(&name))
        .and_then(|declarator| binding_symbol(&declarator.id))
}

/// The returns of one function, not counting the functions nested in it.
struct OwnReturns<'s, 'a> {
    script: &'s Script<'a>,
    register: SymbolId,
    edits: Edits,
    /// Whether something reads the register after a return: a nested function or a `finally`.
    can_be_read_later: bool,
}

impl<'a> Visit<'a> for OwnReturns<'_, 'a> {
    fn visit_return_statement(&mut self, result: &ReturnStatement<'a>) {
        self.store_in_return(result);
        walk::walk_return_statement(self, result);
    }

    fn visit_block_statement(&mut self, block: &BlockStatement<'a>) {
        self.stores_before_returns(&block.body);
        walk::walk_block_statement(self, block);
    }

    fn visit_try_statement(&mut self, statement: &TryStatement<'a>) {
        self.can_be_read_later |= statement.finalizer.is_some();
        walk::walk_try_statement(self, statement);
    }

    fn visit_function(&mut self, function: &Function<'a>, _: ScopeFlags) {
        self.can_be_read_later |= self.is_register_named_in(function.span);
    }

    fn visit_arrow_function_expression(&mut self, arrow: &ArrowFunctionExpression<'a>) {
        self.can_be_read_later |= self.is_register_named_in(arrow.span);
    }
}

impl OwnReturns<'_, '_> {
    fn stores_before_returns(&mut self, statements: &[Statement]) {
        for pair in statements.windows(2) {
            if let [
                Statement::ExpressionStatement(store),
                Statement::ReturnStatement(result),
            ] = pair
                && let Some(returned) = &result.argument
                && self.is_register(returned)
            {
                self.store_before_return(store, result);
            }
        }
    }

    /// `register = value; return register;` is `return value;`, also when the store ends a list:
    /// `a(), register = value; return register;` is `a(); return value;`.
    fn store_before_return(&mut self, store: &ExpressionStatement, result: &ReturnStatement) {
        let (before, last) = match &store.expression {
            Expression::SequenceExpression(sequence) => match sequence.expressions.as_slice() {
                [.., before, last] => (Some(before), last),
                _ => return,
            },
            only => (None, only),
        };
        let Some(value) = self.stored(last) else {
            return;
        };

        let value = self.script.text(value.span());
        let (start, text) = match before {
            Some(before) => (before.span().end, format!("; return {value};")),
            None => (store.span.start, format!("return {value};")),
        };
        self.edits.replace(Span::new(start, result.span.end), text);
    }

    /// `return register = value, register;` and `return void (register = value), register;`
    fn store_in_return(&mut self, result: &ReturnStatement) {
        let Some(Expression::SequenceExpression(sequence)) = &result.argument else {
            return;
        };
        let (store, last) = match sequence.expressions.as_slice() {
            [store, last] => (store, last),
            // The handler names the value again after storing it; naming a plain value does nothing.
            [store, again, last] if is_plain(again) => (store, last),
            _ => return,
        };
        let store = match store {
            Expression::UnaryExpression(unary) if unary.operator.is_void() => &unary.argument,
            store => store,
        };

        if self.is_register(last)
            && let Some(value) = self.stored(store)
        {
            let value = self.script.text(value.span());
            self.edits.replace(result.span, format!("return {value};"));
        }
    }

    /// `register = value` gives the value.
    fn stored<'e, 'a>(&self, expression: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
        let Expression::AssignmentExpression(assignment) = expression else {
            return None;
        };
        let (variable, value) = plain_assignment(self.script, assignment)?;
        (variable == self.register).then_some(value)
    }

    fn is_register(&self, expression: &Expression) -> bool {
        matches!(expression, Expression::Identifier(identifier) if self.script.symbol(identifier) == Some(self.register))
    }

    fn is_register_named_in(&self, span: Span) -> bool {
        let semantic = &self.script.semantic;
        semantic
            .symbol_references(self.register)
            .any(|reference| span.contains_inclusive(semantic.reference_span(reference)))
    }
}

/// A literal, a variable, or `!0` and the like: evaluating it has no effect.
fn is_plain(expression: &Expression) -> bool {
    match expression {
        Expression::Identifier(_) => true,
        Expression::UnaryExpression(unary) => unary.argument.is_literal(),
        expression => expression.is_literal(),
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::plain_returns;

    #[test]
    fn returns_the_value_stored_in_the_return_register() {
        let program = "function f(t) { var r4; if (t) return r4 = t.a, r4; if (t === 0) return void (r4 = 1), r4; r4 = g(t); return r4; }";
        let expected =
            "function f(t) { var r4; if (t) return t.a; if (t === 0) return 1; return g(t); }";
        assert_eq!(once(program, plain_returns), expected);
    }

    #[test]
    fn returns_a_plain_value_the_handler_names_twice() {
        let program =
            "function f(t) { var r4; if (t) return r4 = !0, !0, r4; return r4 = t, t, r4; }";
        let expected = "function f(t) { var r4; if (t) return !0; return t; }";
        assert_eq!(once(program, plain_returns), expected);
    }

    #[test]
    fn returns_the_value_a_list_ends_by_storing() {
        let program = "function f(t) { var r4; g(t), h(t), r4 = void 0; return r4; }";
        let expected = "function f(t) { var r4; g(t), h(t); return void 0; }";
        assert_eq!(once(program, plain_returns), expected);
    }

    #[test]
    fn keeps_a_return_that_evaluates_something_after_the_store() {
        let program = "function f(t) { var r4; return r4 = g(t), g(t), r4; }";
        assert_eq!(once(program, plain_returns), program);
    }

    #[test]
    fn keeps_the_register_when_a_finally_block_could_read_it() {
        let program = "function f(t) { var r4; try { r4 = t; return r4; } finally { h(r4); } }";
        assert_eq!(once(program, plain_returns), program);
    }
}
