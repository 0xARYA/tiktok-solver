//! Drops `x = undefined` where `x` is a variable that is still `undefined`.
//!
//! The bytecode gives every shared register a fresh cell on entry, which comes out as an
//! assignment of `undefined` to a variable nothing has touched yet.

use std::collections::BTreeSet;

use crate::syntax::{Edits, Script, binding_symbol};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::{ScopeId, SymbolId};
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

use super::assignments::plain_assignment;
use super::is_undefined;

pub fn drop_redundant_initializers(script: &Script) -> Edits {
    let mut pass = Initializers {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Initializers<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Initializers<'_, 'a> {
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        if let (Some(body), Some(scope)) = (&function.body, function.scope_id.get()) {
            self.entry(&body.statements, scope);
        }
        walk::walk_function(self, function, flags);
    }
}

impl<'a> Initializers<'_, 'a> {
    /// Walks the statements a call runs first, for as long as nothing has been called and
    /// so no inner function can have run.
    fn entry(&mut self, statements: &[Statement<'a>], scope: ScopeId) {
        let mut touched = Touched {
            script: self.script,
            variables: BTreeSet::new(),
            has_called: false,
        };

        for statement in statements {
            match statement {
                Statement::FunctionDeclaration(_) => {}
                Statement::VariableDeclaration(declaration) => {
                    for declarator in &declaration.declarations {
                        self.declarator(declarator, &mut touched);
                    }
                }
                Statement::ExpressionStatement(statement)
                    if self.resets_untouched(&statement.expression, scope, &touched) =>
                {
                    self.edits.delete(statement.span);
                }
                statement => touched.visit_statement(statement),
            }

            if touched.has_called {
                return;
            }
        }
    }

    fn declarator(&mut self, declarator: &VariableDeclarator<'a>, touched: &mut Touched<'_, 'a>) {
        let Some(value) = &declarator.init else {
            return;
        };
        let variable = binding_symbol(&declarator.id);
        let is_untouched = variable.is_some_and(|variable| !touched.variables.contains(&variable));

        if is_untouched && is_undefined(value) {
            let name = declarator.id.span();
            self.edits.delete(Span::new(name.end, declarator.span.end));
        } else {
            touched.visit_expression(value);
            touched.variables.extend(variable);
        }
    }

    /// `x = undefined` for a `var` of this function that nothing has read or written yet.
    fn resets_untouched(&self, expression: &Expression, scope: ScopeId, touched: &Touched) -> bool {
        let Expression::AssignmentExpression(assignment) = expression else {
            return false;
        };
        let Some((variable, value)) = plain_assignment(self.script, assignment) else {
            return false;
        };

        let semantic = &self.script.semantic;
        let is_own_variable = semantic.symbol_scope(variable) == scope
            && matches!(
                semantic.symbol_declaration(variable).kind(),
                AstKind::VariableDeclarator(_)
            );
        is_own_variable && is_undefined(value) && !touched.variables.contains(&variable)
    }
}

/// What the statements seen so far name, and whether any of them calls something.
struct Touched<'s, 'a> {
    script: &'s Script<'a>,
    variables: BTreeSet<SymbolId>,
    has_called: bool,
}

impl<'a> Visit<'a> for Touched<'_, 'a> {
    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        self.variables.extend(self.script.symbol(identifier));
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        self.has_called = true;
        walk::walk_call_expression(self, call);
    }

    fn visit_new_expression(&mut self, new: &NewExpression<'a>) {
        self.has_called = true;
        walk::walk_new_expression(self, new);
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::drop_redundant_initializers;

    #[test]
    fn drops_undefined_given_to_a_variable_nothing_has_touched() {
        let program = "function f() { var a = void 0, b; b = undefined; a = g(); b = undefined; }";
        let expected = "function f() { var a, b;  a = g(); b = undefined; }";
        assert_eq!(once(program, drop_redundant_initializers), expected);
    }

    #[test]
    fn keeps_undefined_given_to_a_parameter_or_a_variable_already_written() {
        let program = "function f(p) { var a; p = undefined; a = 1; a = undefined; }";
        assert_eq!(once(program, drop_redundant_initializers), program);
    }

    #[test]
    fn keeps_undefined_given_to_a_variable_declared_with_a_value() {
        let program = "function f() { var a = 1; a = undefined; return a; }";
        assert_eq!(once(program, drop_redundant_initializers), program);
    }
}
