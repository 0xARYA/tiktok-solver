//! Drops declarations of variables nothing names.

use std::collections::BTreeSet;

use crate::syntax::{Edits, Script, binding_symbol};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::{NodeId, SymbolId};
use oxc::span::Span;

use super::assignments::statement_assigning_to;

pub fn drop_unused_variables(script: &Script) -> Edits {
    let mut pass = Unused {
        script,
        edits: Edits::default(),
        write_only: BTreeSet::new(),
    };
    pass.drop_plain_stores();
    pass.visit_program(script.program);
    pass.edits
}

struct Unused<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
    /// Variables nothing reads, whose stores are gone.
    write_only: BTreeSet<SymbolId>,
}

impl<'a> Visit<'a> for Unused<'_, 'a> {
    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'a>) {
        let removed: Vec<bool> = declaration
            .declarations
            .iter()
            .map(|declarator| self.is_unused(declarator))
            .collect();
        self.edits.remove_declarators(declaration, &removed);

        walk::walk_variable_declaration(self, declaration);
    }

    /// `catch (e)` whose handler never names `e` is `catch`.
    fn visit_catch_clause(&mut self, clause: &CatchClause<'a>) {
        if let Some(parameter) = &clause.param
            && let Some(caught) = binding_symbol(&parameter.pattern)
            && self.script.semantic.scoping().symbol_is_unused(caught)
        {
            let head = Span::new(clause.span.start, clause.body.span.start);
            self.edits.replace(head, "catch ");
        }

        walk::walk_catch_clause(self, clause);
    }

    /// A declaration in a loop head is part of the loop's syntax and stays.
    fn visit_for_statement(&mut self, statement: &ForStatement<'a>) {
        self.visit_statement(&statement.body);
    }

    fn visit_for_in_statement(&mut self, statement: &ForInStatement<'a>) {
        self.visit_statement(&statement.body);
    }

    fn visit_for_of_statement(&mut self, statement: &ForOfStatement<'a>) {
        self.visit_statement(&statement.body);
    }
}

impl Unused<'_, '_> {
    /// Deletes the stores into variables that are never read, when each store is a whole
    /// statement of the form `x = <variable or literal>`.
    fn drop_plain_stores(&mut self) {
        let semantic = &self.script.semantic;
        for symbol in semantic.scoping().symbol_ids() {
            let is_variable = matches!(
                semantic.symbol_declaration(symbol).kind(),
                AstKind::VariableDeclarator(_)
            );
            let stores: Option<Vec<Span>> = semantic
                .symbol_references(symbol)
                .map(|reference| self.plain_store(reference.node_id()))
                .collect();

            if let Some(stores) = stores.filter(|stores| is_variable && !stores.is_empty()) {
                for store in stores {
                    self.edits.delete(store);
                }
                self.write_only.insert(symbol);
            }
        }
    }

    /// The statement, when the reference is the target of `x = <variable or literal>;`.
    fn plain_store(&self, reference: NodeId) -> Option<Span> {
        let (statement, value) = statement_assigning_to(self.script, reference)?;
        is_plain(value).then_some(statement)
    }

    /// Never named again, and given nothing whose evaluation matters.
    fn is_unused(&self, declarator: &VariableDeclarator) -> bool {
        let is_unnamed = binding_symbol(&declarator.id).is_some_and(|variable| {
            self.script.semantic.scoping().symbol_is_unused(variable)
                || self.write_only.contains(&variable)
        });
        is_unnamed && declarator.init.as_ref().is_none_or(is_plain)
    }
}

/// A variable, `this` or a literal: evaluating it does nothing.
fn is_plain(expression: &Expression) -> bool {
    match expression {
        Expression::ThisExpression(_) | Expression::Identifier(_) => true,
        expression => expression.is_literal(),
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::drop_unused_variables;

    #[test]
    fn drops_variables_nothing_names() {
        let program = "function f() { var r4, r5 = this, r6 = arguments; return r4; }";
        assert_eq!(
            once(program, drop_unused_variables),
            "function f() { var r4; return r4; }"
        );
    }

    #[test]
    fn drops_a_variable_that_is_only_ever_given_plain_values() {
        let program = "function f() { var a, b; a = g; b = h(); a = 1; return b; }";
        assert_eq!(
            once(program, drop_unused_variables),
            "function f() { var b;  b = h();  return b; }"
        );
    }

    #[test]
    fn drops_a_catch_binding_the_handler_never_names() {
        let program = "try { f(); } catch (caught) { g(); } try { f(); } catch (e) { g(e); }";
        let expected = "try { f(); } catch { g(); } try { f(); } catch (e) { g(e); }";
        assert_eq!(once(program, drop_unused_variables), expected);
    }

    #[test]
    fn keeps_a_variable_given_a_value_that_is_computed() {
        let program = "function f() { var a = g(); for (var i = 0;;) {} }";
        assert_eq!(once(program, drop_unused_variables), program);
    }
}
