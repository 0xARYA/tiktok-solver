use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

/// The parts of a body that do not run exactly once, in source order.
#[derive(Default)]
pub struct Regions {
    /// Runs at most once: branch arms, short-circuit operands, catch clauses.
    branches: Vec<Span>,
    /// Runs later or repeatedly: loops and nested functions.
    deferred: Vec<Span>,
}

impl Regions {
    pub fn of_function_body(body: &FunctionBody) -> Self {
        let mut regions = Self::default();
        regions.visit_function_body(body);
        regions
    }

    pub fn of_program(program: &Program) -> Self {
        let mut regions = Self::default();
        regions.visit_program(program);
        regions
    }

    pub fn in_deferred(&self, span: Span) -> bool {
        is_within(&self.deferred, span)
    }

    pub fn is_conditional(&self, span: Span) -> bool {
        is_within(&self.branches, span) || self.in_deferred(span)
    }
}

fn is_within(regions: &[Span], span: Span) -> bool {
    regions.iter().any(|region| region.contains_inclusive(span))
}

impl<'a> Visit<'a> for Regions {
    fn visit_if_statement(&mut self, statement: &IfStatement<'a>) {
        self.branches.push(statement.consequent.span());
        self.branches
            .extend(statement.alternate.as_ref().map(GetSpan::span));
        walk::walk_if_statement(self, statement);
    }

    fn visit_conditional_expression(&mut self, conditional: &ConditionalExpression<'a>) {
        self.branches
            .extend([conditional.consequent.span(), conditional.alternate.span()]);
        walk::walk_conditional_expression(self, conditional);
    }

    fn visit_logical_expression(&mut self, logical: &LogicalExpression<'a>) {
        self.branches.push(logical.right.span());
        walk::walk_logical_expression(self, logical);
    }

    fn visit_switch_case(&mut self, case: &SwitchCase<'a>) {
        self.branches.push(case.span);
        walk::walk_switch_case(self, case);
    }

    fn visit_catch_clause(&mut self, clause: &CatchClause<'a>) {
        self.branches.push(clause.span);
        walk::walk_catch_clause(self, clause);
    }

    /// The initializer of a `for` runs once; the rest repeats.
    fn visit_for_statement(&mut self, statement: &ForStatement<'a>) {
        let repeated = [
            statement.test.as_ref().map(GetSpan::span),
            statement.update.as_ref().map(GetSpan::span),
            Some(statement.body.span()),
        ];

        self.deferred.extend(repeated.into_iter().flatten());
        walk::walk_for_statement(self, statement);
    }

    fn visit_while_statement(&mut self, statement: &WhileStatement<'a>) {
        self.deferred.push(statement.span);
        walk::walk_while_statement(self, statement);
    }

    fn visit_do_while_statement(&mut self, statement: &DoWhileStatement<'a>) {
        self.deferred.push(statement.span);
        walk::walk_do_while_statement(self, statement);
    }

    /// What a `for`-`in` or `for`-`of` iterates over is evaluated once.
    fn visit_for_in_statement(&mut self, statement: &ForInStatement<'a>) {
        self.deferred.push(statement.body.span());
        walk::walk_for_in_statement(self, statement);
    }

    fn visit_for_of_statement(&mut self, statement: &ForOfStatement<'a>) {
        self.deferred.push(statement.body.span());
        walk::walk_for_of_statement(self, statement);
    }

    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        self.deferred.push(function.span);
        walk::walk_function(self, function, flags);
    }

    fn visit_arrow_function_expression(&mut self, arrow: &ArrowFunctionExpression<'a>) {
        self.deferred.push(arrow.span);
        walk::walk_arrow_function_expression(self, arrow);
    }
}
