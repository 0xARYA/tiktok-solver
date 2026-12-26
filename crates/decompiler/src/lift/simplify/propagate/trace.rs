use std::collections::{HashMap, HashSet};

use crate::syntax::{Regions, Script, binding_symbol};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::SymbolId;
use oxc::span::{GetSpan, Span};

use crate::lift::simplify::inline::is_pool;
use crate::lift::simplify::is_fixed_name;

/// Follows each reassigned local through the body in evaluation order.
pub struct Trace<'s, 'a> {
    script: &'s Script<'a>,
    regions: Regions,
    /// The constant each local holds at the point reached.
    values: HashMap<SymbolId, String>,
    reads: Vec<(SymbolId, Span, String)>,
    /// Assignments that set a local to a constant, by where they start.
    definitions: HashMap<u32, (SymbolId, String)>,
    /// Locals whose value could not be followed; these are left alone.
    abandoned: HashSet<SymbolId>,
}

impl<'s, 'a> Trace<'s, 'a> {
    pub fn new(script: &'s Script<'a>) -> Self {
        let regions = Regions::of_program(script.program);
        Self {
            script,
            regions,
            values: HashMap::new(),
            reads: Vec::new(),
            definitions: HashMap::new(),
            abandoned: HashSet::new(),
        }
    }

    fn tracked(&self, symbol: Option<SymbolId>) -> Option<SymbolId> {
        symbol.filter(|symbol| self.script.is_reassigned(*symbol))
    }

    /// Records `symbol = value` at `span`, or abandons the local when the value is not a constant here.
    fn define(&mut self, symbol: SymbolId, span: Span, value: &Expression) -> Option<String> {
        let constant = self
            .constant(value)
            .filter(|_| !self.regions.is_conditional(span));
        let Some(constant) = constant else {
            self.abandoned.insert(symbol);
            return None;
        };

        self.values.insert(symbol, constant.clone());
        Some(constant)
    }

    /// The text of an expression built only from operands, pool entries and followed locals.
    fn constant(&self, expression: &Expression) -> Option<String> {
        match expression {
            Expression::Identifier(identifier) => match self.script.symbol(identifier) {
                Some(local) => self.values.get(&local).cloned(),
                None => is_fixed_name(&identifier.name).then(|| identifier.name.to_string()),
            },
            Expression::StringLiteral(_) | Expression::NumericLiteral(_) => {
                Some(self.script.text(expression.span()).to_string())
            }
            Expression::ComputedMemberExpression(member) => {
                let pool = match &member.object {
                    Expression::ComputedMemberExpression(_) => self.constant(&member.object)?,
                    pool => self.script.text(pool.span()).to_string(),
                };
                let index = self.constant(&member.expression)?;
                is_pool(&member.object).then(|| format!("{pool}[{index}]"))
            }
            Expression::BinaryExpression(binary) if binary.operator == BinaryOperator::Addition => {
                Some(format!(
                    "({}+{})",
                    self.constant(&binary.left)?,
                    self.constant(&binary.right)?
                ))
            }
            _ => None,
        }
    }

    pub fn is_followed(&self, symbol: SymbolId) -> bool {
        self.script.is_reassigned(symbol) && !self.abandoned.contains(&symbol)
    }

    /// The constant an assignment gives a local that was followed to the end.
    pub fn definition(&self, assignment: &AssignmentExpression) -> Option<&str> {
        let (symbol, constant) = self.definitions.get(&assignment.span.start)?;
        self.is_followed(*symbol).then_some(constant)
    }

    /// Where the locals that were followed to the end are read, and the constant each read gives.
    pub fn followed_reads(&self) -> impl Iterator<Item = (Span, &str)> {
        self.reads
            .iter()
            .filter(|(symbol, ..)| self.is_followed(*symbol))
            .map(|(_, span, constant)| (*span, constant.as_str()))
    }
}

impl<'a> Visit<'a> for Trace<'_, 'a> {
    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        walk::walk_variable_declarator(self, declarator);

        let symbol = self.tracked(binding_symbol(&declarator.id));
        if let (Some(symbol), Some(init)) = (symbol, &declarator.init) {
            self.define(symbol, declarator.span, init);
        }
    }

    /// The right side is read before the local changes.
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        let target = match &assignment.left {
            AssignmentTarget::AssignmentTargetIdentifier(target) => {
                self.tracked(self.script.symbol(target))
            }
            _ => None,
        };
        let Some(symbol) = target else {
            return walk::walk_assignment_expression(self, assignment);
        };

        self.visit_expression(&assignment.right);

        if assignment.operator != AssignmentOperator::Assign {
            self.abandoned.insert(symbol);
        } else if let Some(constant) = self.define(symbol, assignment.span, &assignment.right) {
            self.definitions
                .insert(assignment.span.start, (symbol, constant));
        }
    }

    fn visit_update_expression(&mut self, update: &UpdateExpression<'a>) {
        if let SimpleAssignmentTarget::AssignmentTargetIdentifier(target) = &update.argument {
            self.abandoned
                .extend(self.tracked(self.script.symbol(target)));
        } else {
            walk::walk_update_expression(self, update);
        }
    }

    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        let Some(symbol) = self.tracked(self.script.symbol(identifier)) else {
            return;
        };

        let is_settled =
            !self.regions.in_deferred(identifier.span) || self.script.is_assigned_once(symbol);
        if let Some(value) = self.values.get(&symbol).filter(|_| is_settled) {
            self.reads.push((symbol, identifier.span, value.clone()));
        } else {
            self.abandoned.insert(symbol);
        }
    }
}
