use oxc::ast::ast::*;
use oxc::semantic::SymbolId;

use crate::syntax::{Script, binding_name, binding_symbol};

/// Shorter arrays beside the dispatcher are not its constant pools.
const SMALLEST_POOL: usize = 50;

/// The functions and variables declared directly in the closure that holds the dispatcher.
#[derive(Default)]
pub struct Siblings<'a> {
    pub functions: Vec<(SymbolId, &'a Function<'a>)>,
    variables: Vec<Variable<'a>>,
}

struct Variable<'a> {
    symbol: SymbolId,
    name: &'a str,
    /// The initializer and whatever the closure's own statements assign, in order.
    values: Vec<&'a Expression<'a>>,
}

impl<'a> Siblings<'a> {
    pub fn of(script: &Script<'a>, closure: &'a Function<'a>) -> Self {
        let mut siblings = Self::default();

        for statement in closure.body.iter().flat_map(|body| &body.statements) {
            match statement {
                Statement::FunctionDeclaration(function) => siblings.declare_function(function),
                Statement::VariableDeclaration(declaration) => {
                    for declarator in &declaration.declarations {
                        siblings.declare_variable(declarator);
                    }
                }
                Statement::ExpressionStatement(statement) => {
                    siblings.assign(script, &statement.expression)
                }
                _ => {}
            }
        }

        siblings
    }

    fn declare_function(&mut self, function: &'a Function<'a>) {
        if let Some(symbol) = function.id.as_ref().and_then(|name| name.symbol_id.get()) {
            self.functions.push((symbol, function));
        }
    }

    fn declare_variable(&mut self, declarator: &'a VariableDeclarator<'a>) {
        let (Some(symbol), Some(name)) =
            (binding_symbol(&declarator.id), binding_name(&declarator.id))
        else {
            return;
        };

        if let Some(Expression::FunctionExpression(function)) = &declarator.init {
            self.functions.push((symbol, function));
        }

        self.variables.push(Variable {
            symbol,
            name,
            values: declarator.init.iter().collect(),
        });
    }

    fn assign(&mut self, script: &Script<'a>, expression: &'a Expression<'a>) {
        match expression {
            Expression::SequenceExpression(sequence) => {
                for expression in &sequence.expressions {
                    self.assign(script, expression);
                }
            }

            Expression::AssignmentExpression(assignment) => {
                let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left else {
                    return;
                };

                let symbol = script.symbol(target);
                let mut variables = self.variables.iter_mut();
                if let Some(variable) = variables.find(|known| Some(known.symbol) == symbol) {
                    variable.values.push(&assignment.right);
                }
            }

            _ => {}
        }
    }

    pub fn symbol(&self, name: &str) -> Option<SymbolId> {
        let functions = self
            .functions
            .iter()
            .filter_map(|(symbol, function)| Some((*symbol, function.id.as_ref()?.name.as_str())));
        let variables = self
            .variables
            .iter()
            .map(|variable| (variable.symbol, variable.name));

        functions
            .chain(variables)
            .find(|(_, declared)| *declared == name)
            .map(|(symbol, _)| symbol)
    }

    /// The first value the variable is given.
    pub fn value(&self, name: &str) -> Option<&'a Expression<'a>> {
        let mut variables = self.variables.iter();
        let variable = variables.find(|variable| variable.name == name)?;
        variable.values.first().copied()
    }

    /// The largest array literal whose elements are all of the given kind, with its variable.
    pub fn largest_array(
        &self,
        is_element: impl Fn(&ArrayExpressionElement) -> bool,
    ) -> Option<(SymbolId, &'a ArrayExpression<'a>)> {
        let arrays = self.variables.iter().flat_map(|variable| {
            variable.values.iter().filter_map(|value| match value {
                Expression::ArrayExpression(array) => Some((variable.symbol, &**array)),
                _ => None,
            })
        });

        arrays
            .filter(|(_, array)| array.elements.len() >= SMALLEST_POOL)
            .filter(|(_, array)| array.elements.iter().all(&is_element))
            .max_by_key(|(_, array)| array.elements.len())
    }
}
