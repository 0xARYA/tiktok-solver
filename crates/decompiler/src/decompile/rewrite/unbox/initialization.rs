//! Whether a box is made before any inner function could have copied the one before it.

use crate::decompile::rewrite::is_within_scope;
use crate::syntax::Script;
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::{NodeId, ScopeId};
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

/// Whether the node sits in a loop of its function, and so can run more than once per call.
pub fn is_repeated(script: &Script, node: NodeId) -> bool {
    script
        .semantic
        .nodes()
        .ancestor_kinds(node)
        .take_while(|kind| !matches!(kind, AstKind::Function(_)))
        .any(AstKind::is_iteration_statement)
}

/// Whether everything its function runs before `creation` is plain setup: nothing in it can call
/// one of the function's own inner functions, so none of them holds a copy of an earlier box.
///
/// Setup is: declarations, loops with empty bodies, code that calls nothing, and code that
/// touches none of the function's own variables (so it cannot reach an inner function).
pub fn precedes_inner_calls(script: &Script, creation: NodeId) -> bool {
    let nodes = script.semantic.nodes();
    let Some(function) = nodes
        .ancestor_kinds(creation)
        .find_map(AstKind::as_function)
    else {
        return false;
    };
    let (Some(body), Some(scope)) = (&function.body, function.scope_id.get()) else {
        return false;
    };

    let setup = Setup { script, scope };
    let created_at = nodes.kind(creation).span();
    for statement in &body.statements {
        if statement.span().contains_inclusive(created_at) {
            return setup.allows_up_to(statement, created_at);
        }
        if !setup.allows(statement) {
            return false;
        }
    }
    false
}

struct Setup<'s, 'a> {
    script: &'s Script<'a>,
    /// The scope of the function whose setup this is.
    scope: ScopeId,
}

impl Setup<'_, '_> {
    fn allows(&self, statement: &Statement) -> bool {
        match statement {
            Statement::FunctionDeclaration(_) | Statement::EmptyStatement(_) => true,
            Statement::ForStatement(looping)
                if !matches!(looping.body, Statement::EmptyStatement(_)) =>
            {
                false
            }
            statement => self.is_harmless(statement, statement.span()),
        }
    }

    /// The statement making the box: a list of assignments, harmless up to the one in question.
    /// A `return` evaluates its list the same way before it leaves.
    fn allows_up_to(&self, statement: &Statement, created_at: Span) -> bool {
        match statement {
            Statement::ExpressionStatement(_)
            | Statement::VariableDeclaration(_)
            | Statement::ReturnStatement(_) => {
                self.is_harmless(statement, Span::new(statement.span().start, created_at.end))
            }
            _ => false,
        }
    }

    /// Whether the part of `statement` inside `span` either calls nothing or touches none of the function's variables.
    fn is_harmless(&self, statement: &Statement, span: Span) -> bool {
        let mut scan = Scan {
            setup: self,
            within: span,
            calls: false,
            touches_locals: false,
            nesting: 0,
        };
        scan.visit_statement(statement);
        !scan.calls || !scan.touches_locals
    }

    fn is_local(&self, identifier: &IdentifierReference) -> bool {
        self.script.symbol(identifier).is_some_and(|variable| {
            let declared_in = self.script.semantic.symbol_scope(variable);
            is_within_scope(self.script, declared_in, self.scope)
        })
    }
}

/// Looks at the code inside one span, not counting the bodies of functions defined there.
struct Scan<'s, 'p, 'a> {
    setup: &'p Setup<'s, 'a>,
    within: Span,
    calls: bool,
    touches_locals: bool,
    /// How many function bodies deep inside the span the visit is.
    nesting: u32,
}

impl Scan<'_, '_, '_> {
    fn counts(&self, span: Span) -> bool {
        self.nesting == 0 && self.within.contains_inclusive(span)
    }
}

impl<'a> Visit<'a> for Scan<'_, '_, 'a> {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        self.calls |= self.counts(call.span);
        walk::walk_call_expression(self, call);
    }

    fn visit_new_expression(&mut self, new: &NewExpression<'a>) {
        self.calls |= self.counts(new.span);
        walk::walk_new_expression(self, new);
    }

    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        self.touches_locals |= self.counts(identifier.span) && self.setup.is_local(identifier);
    }

    fn visit_this_expression(&mut self, this: &ThisExpression) {
        self.touches_locals |= self.counts(this.span);
    }

    /// Defining a function runs none of it. Its body is skipped when the definition is inside the span.
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        let defined_within = self.within.contains_inclusive(function.span);

        self.nesting += u32::from(defined_within);
        walk::walk_function(self, function, flags);
        self.nesting -= u32::from(defined_within);
    }
}
