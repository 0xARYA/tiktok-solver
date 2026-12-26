use crate::extract::Role;
use crate::syntax::{Edits, Script, binding_symbol, is_named};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::SymbolId;
use oxc::span::GetSpan;

use super::is_fixed_name;
use crate::lift::names::{DECRYPTED, FRAME_PARENT};

/// Replaces locals that only name an operand or a pool entry with what they name.
pub fn constants(script: &Script) -> Edits {
    let mut inliner = Inliner {
        script,
        edits: Edits::default(),
    };
    inliner.visit_program(script.program);
    inliner.edits
}

struct Inliner<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl Inliner<'_, '_> {
    /// The local and its value, when the local only names a constant, or is never read and costs nothing to compute.
    fn inlinable<'e, 'a>(
        &self,
        declarator: &'e VariableDeclarator<'a>,
    ) -> Option<(SymbolId, &'e Expression<'a>)> {
        let local = binding_symbol(&declarator.id)?;
        let value = declarator.init.as_ref()?;

        let names_a_constant = !value.is_literal() && self.is_constant(value);
        let is_unread = self.script.semantic.scoping().symbol_is_unused(local);
        let is_inlinable = (names_a_constant || is_unread && is_free_of_effects(value))
            && !self.script.is_reassigned(local);
        is_inlinable.then_some((local, value))
    }

    fn is_constant(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Identifier(identifier) => {
                let is_local = self.script.symbol(identifier).is_some();
                !is_local && is_fixed_name(&identifier.name)
            }
            Expression::StringLiteral(_) | Expression::NumericLiteral(_) => true,
            Expression::ComputedMemberExpression(member) => {
                is_pool(&member.object) && self.is_constant(&member.expression)
            }
            Expression::StaticMemberExpression(member) => {
                member.property.name == FRAME_PARENT && self.is_constant(&member.object)
            }
            Expression::BinaryExpression(binary) => {
                binary.operator == BinaryOperator::Addition
                    && self.is_constant(&binary.left)
                    && self.is_constant(&binary.right)
            }
            _ => false,
        }
    }

    /// Writes the value everywhere the local is named.
    fn inline(&mut self, local: SymbolId, value: &Expression) {
        let text = self.script.text(value.span());
        let text = match value {
            Expression::BinaryExpression(_) => format!("({text})"),
            _ => text.to_string(),
        };

        let semantic = &self.script.semantic;
        for reference in semantic.scoping().get_resolved_references(local) {
            self.edits
                .replace(semantic.reference_span(reference), text.clone());
        }
    }
}

impl<'a> Visit<'a> for Inliner<'_, 'a> {
    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'a>) {
        let mut removed = Vec::new();
        for declarator in &declaration.declarations {
            let inlinable = self.inlinable(declarator);
            if let Some((local, value)) = inlinable {
                self.inline(local, value);
            }

            removed.push(inlinable.is_some());
        }

        if removed.contains(&true) {
            self.edits.remove_declarators(declaration, &removed);
        }

        walk::walk_variable_declaration(self, declaration);
    }
}

/// Names, literals, pool entries and sums of those.
pub fn is_free_of_effects(expression: &Expression) -> bool {
    match expression {
        Expression::Identifier(_) => true,
        Expression::ComputedMemberExpression(member) => {
            is_pool(&member.object) && is_free_of_effects(&member.expression)
        }
        Expression::BinaryExpression(binary) => {
            is_free_of_effects(&binary.left) && is_free_of_effects(&binary.right)
        }
        expression => expression.is_literal(),
    }
}

/// `STRINGS`, `NUMBERS`, `STR`, or `STR[<constant>]`.
pub fn is_pool(expression: &Expression) -> bool {
    match expression {
        Expression::ComputedMemberExpression(member) => is_named(&member.object, DECRYPTED),
        name => [Role::Strings.name(), Role::Numbers.name(), DECRYPTED]
            .into_iter()
            .any(|pool| is_named(name, pool)),
    }
}
