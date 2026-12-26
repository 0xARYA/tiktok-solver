//! Declares a variable where it first gets a value: `var r7; ... r7 = x;` reads `var r7 = x;`.
//!
//! `var` is hoisted, so where the declaration is written changes nothing. It moves only to an
//! assignment that is the first mention of the variable among the statements of a block that
//! holds every mention of it, so that each use comes after the declaration on the page as well.

use std::collections::BTreeSet;

use crate::syntax::{Edits, Script, binding_symbol};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::SymbolId;
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

use super::assignments::plain_assignment;
use super::remove_variables;

pub fn declare_at_first_assignment(script: &Script) -> Edits {
    let mut pass = Declarations {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Declarations<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Declarations<'_, 'a> {
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        if let Some(body) = &function.body {
            self.move_declarations(&body.statements);
        }
        walk::walk_function(self, function, flags);
    }
}

impl Declarations<'_, '_> {
    fn move_declarations(&mut self, body: &[Statement]) {
        let without_value = leading_declarations(body)
            .flat_map(|declaration| &declaration.declarations)
            .filter(|declarator| declarator.init.is_none())
            .filter_map(|declarator| binding_symbol(&declarator.id))
            .collect();
        let moved = self.declare_in(body, without_value);

        for declaration in leading_declarations(body) {
            remove_variables(&mut self.edits, declaration, |variable| {
                moved.contains(&variable)
            });
        }
    }

    /// Declares each waiting variable at its first assignment in these statements. One that a
    /// block inside a statement keeps to itself is declared in that block instead, next to the
    /// code that uses it. Returns the variables that found a place.
    fn declare_in(
        &mut self,
        statements: &[Statement],
        mut waiting: BTreeSet<SymbolId>,
    ) -> BTreeSet<SymbolId> {
        let mut moved = BTreeSet::new();

        for statement in statements {
            match self.opening_assignment(statement) {
                Some((variable, start)) if waiting.contains(&variable) => {
                    self.edits.replace(Span::empty(start), "var ");
                    moved.insert(variable);
                }
                _ => {
                    for block in blocks_of(statement) {
                        let kept_inside = waiting
                            .iter()
                            .copied()
                            .filter(|variable| self.is_only_mentioned_in(*variable, block.span))
                            .collect();
                        moved.extend(self.declare_in(&block.body, kept_inside));
                    }
                }
            }

            // Whatever a statement mentions is no longer waiting for its first mention.
            waiting.retain(|variable| !self.is_mentioned_in(*variable, statement.span()));
        }
        moved
    }

    /// `x = value;` or `for (x = value; ...)`, where the value does not mention `x`: the variable
    /// and where the assignment starts.
    fn opening_assignment(&self, statement: &Statement) -> Option<(SymbolId, u32)> {
        let expression = match statement {
            Statement::ExpressionStatement(statement) => &statement.expression,
            Statement::ForStatement(looping) => looping.init.as_ref()?.as_expression()?,
            _ => return None,
        };
        let Expression::AssignmentExpression(assignment) = expression else {
            return None;
        };
        let (variable, value) = plain_assignment(self.script, assignment)?;

        let reads_itself = self.is_mentioned_in(variable, value.span());
        (!reads_itself).then_some((variable, assignment.span.start))
    }

    fn is_mentioned_in(&self, variable: SymbolId, span: Span) -> bool {
        self.mentions(variable)
            .any(|mention| span.contains_inclusive(mention))
    }

    fn is_only_mentioned_in(&self, variable: SymbolId, span: Span) -> bool {
        self.mentions(variable)
            .all(|mention| span.contains_inclusive(mention))
    }

    /// Where the program names the variable, the functions nested in its own included.
    fn mentions(&self, variable: SymbolId) -> impl Iterator<Item = Span> {
        let semantic = &self.script.semantic;
        semantic
            .scoping()
            .get_resolved_references(variable)
            .map(|reference| semantic.reference_span(reference))
    }
}

/// The `var` statements a body opens with.
fn leading_declarations<'e, 'a>(
    statements: &'e [Statement<'a>],
) -> impl Iterator<Item = &'e VariableDeclaration<'a>> {
    statements.iter().map_while(|statement| match statement {
        Statement::VariableDeclaration(declaration) => Some(&**declaration),
        _ => None,
    })
}

/// The blocks a statement runs as part of itself: the arms of an `if`, the body of a loop,
/// the parts of a `try`.
fn blocks_of<'e, 'a>(statement: &'e Statement<'a>) -> Vec<&'e BlockStatement<'a>> {
    match statement {
        Statement::BlockStatement(block) => vec![block],
        Statement::ForStatement(looping) => blocks_of(&looping.body),
        Statement::ForInStatement(looping) => blocks_of(&looping.body),
        Statement::ForOfStatement(looping) => blocks_of(&looping.body),
        Statement::WhileStatement(looping) => blocks_of(&looping.body),
        Statement::DoWhileStatement(looping) => blocks_of(&looping.body),
        Statement::LabeledStatement(labeled) => blocks_of(&labeled.body),

        Statement::IfStatement(branch) => {
            let mut blocks = blocks_of(&branch.consequent);
            blocks.extend(branch.alternate.iter().flat_map(blocks_of));
            blocks
        }

        Statement::TryStatement(protected) => {
            let mut blocks: Vec<&BlockStatement> = vec![&protected.block];
            blocks.extend(protected.handler.iter().map(|handler| &*handler.body));
            blocks.extend(protected.finalizer.as_deref());
            blocks
        }

        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::declare_at_first_assignment;

    #[test]
    fn declares_a_variable_at_its_first_assignment() {
        let program = "function f(p) { var a, b, c; a = p + 1; for (b = 0; b < a; b++) { c = b; } return c; }";
        let expected = "function f(p) { var c; var a = p + 1; for (var b = 0; b < a; b++) { c = b; } return c; }";
        assert_eq!(once(program, declare_at_first_assignment), expected);
    }

    #[test]
    fn declares_a_variable_inside_the_only_block_that_uses_it() {
        let program =
            "function f(p) { var a, b; try { a = p(); b = a + 1; g(b); } catch (e) { b = 2; } }";
        let expected =
            "function f(p) { var b; try { var a = p(); b = a + 1; g(b); } catch (e) { b = 2; } }";
        assert_eq!(once(program, declare_at_first_assignment), expected);
    }

    #[test]
    fn leaves_a_variable_that_is_mentioned_before_it_is_assigned() {
        let program =
            "function f() { var a, b; function g() { return a; } if (b) b = 1; a = 2; b = 3; }";
        assert_eq!(once(program, declare_at_first_assignment), program);
    }
}
