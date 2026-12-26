//! Unpacks what a minifier packs into expressions back into statements.
//!
//! `a(), b();` is two statements; `a && b();` is an `if`; `return a(), b;` runs `a()` and
//! returns `b`; a body without braces gets them. Each rewrite is the same program written out,
//! one step at a time: the program is parsed again after every round until nothing changes.

mod branches;
mod loops;

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use super::value_text;

/// Nesting is unpacked one level per round. Minified code nests deeper than this only rarely,
/// and what is left then is still correct.
pub const ROUNDS: usize = 24;

/// How many names one `var` statement lists before the next one starts.
const NAMES_PER_DECLARATION: usize = 10;

pub fn unpack_statements(script: &Script) -> Edits {
    let mut pass = Unpack {
        script,
        edits: Edits::default(),
    };
    pass.unpack(&script.program.body);
    pass.visit_program(script.program);
    pass.edits
}

struct Unpack<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Unpack<'_, 'a> {
    fn visit_function_body(&mut self, body: &FunctionBody<'a>) {
        self.unpack(&body.statements);
        walk::walk_function_body(self, body);
    }

    fn visit_block_statement(&mut self, block: &BlockStatement<'a>) {
        self.unpack(&block.body);
        walk::walk_block_statement(self, block);
    }

    fn visit_switch_case(&mut self, case: &SwitchCase<'a>) {
        self.unpack(&case.consequent);
        walk::walk_switch_case(self, case);
    }
}

impl<'a> Unpack<'_, 'a> {
    /// Rewrites the statements that can be written out further. A statement inside one that is
    /// already being rewritten waits for the next round.
    fn unpack(&mut self, statements: &[Statement<'a>]) {
        for statement in statements {
            if self.edits.covers(statement.span()) {
                continue;
            }

            if let Some(written_out) = self.written_out(statement) {
                self.edits.replace(statement.span(), written_out);
            } else {
                self.hoist_from_test(statement);
            }
        }
    }

    fn written_out(&self, statement: &Statement<'a>) -> Option<String> {
        match statement {
            Statement::ExpressionStatement(statement) => self.expression(&statement.expression),
            Statement::VariableDeclaration(declaration) => self.declaration(declaration),
            Statement::ReturnStatement(result) => self.returned(result.argument.as_ref()?),
            Statement::ThrowStatement(thrown) => {
                let (before, last) = self.split_list(&thrown.argument)?;
                Some(format!("{before} throw {};", self.text(last)))
            }
            Statement::IfStatement(branch) => self.branch(branch),
            Statement::LabeledStatement(labeled) => self.labeled(labeled),
            Statement::ForStatement(looping) => self.for_loop(looping),
            Statement::WhileStatement(looping) => self.with_braces(looping.span, &looping.body),
            Statement::DoWhileStatement(looping) => self.with_braces(looping.span, &looping.body),
            Statement::ForInStatement(looping) => self.with_braces(looping.span, &looping.body),
            Statement::ForOfStatement(looping) => self.with_braces(looping.span, &looping.body),
            _ => None,
        }
    }

    /// `if (a, b) ...` is `a; if (b) ...`: the test is the first thing the statement evaluates.
    fn hoist_from_test(&mut self, statement: &Statement<'a>) {
        let test = match statement {
            Statement::IfStatement(branch) => &branch.test,
            Statement::SwitchStatement(switch) => &switch.discriminant,
            _ => return,
        };

        if let Some((before, last)) = self.split_list(test) {
            let start = Span::empty(statement.span().start);
            self.edits.replace(start, format!("{before} "));
            self.edits.replace(test.span(), self.text(last));
        }
    }

    /// `a, b;` is `a; b;`. `a && b;` is `if (a) { b; }`. `a ? b : c;` is `if (a) { b; } else { c; }`.
    fn expression(&self, expression: &Expression<'a>) -> Option<String> {
        match expression {
            Expression::SequenceExpression(sequence) => {
                Some(self.as_statements(&sequence.expressions))
            }

            Expression::LogicalExpression(logical) => {
                let condition = match logical.operator {
                    LogicalOperator::And => self.text(&logical.left).to_string(),
                    LogicalOperator::Or => self.negated(&logical.left),
                    LogicalOperator::Coalesce => return None,
                };
                let guarded = self.as_statement(&logical.right);
                Some(format!("if ({condition}) {{ {guarded} }}"))
            }

            Expression::ConditionalExpression(choice) => Some(format!(
                "if ({}) {{ {} }} else {{ {} }}",
                self.text(&choice.test),
                self.as_statement(&choice.consequent),
                self.as_statement(&choice.alternate)
            )),

            Expression::AssignmentExpression(assignment) => self.assignment(assignment),
            _ => None,
        }
    }

    /// `x = (a, b);` is `a; x = b;`, and `x = a ? b : c ? d : e;` is an `if` chain.
    fn assignment(&self, assignment: &AssignmentExpression<'a>) -> Option<String> {
        let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left else {
            return None;
        };
        if !assignment.operator.is_assign() {
            return None;
        }

        let target = target.name;
        let value = &assignment.right;
        if let Some((before, last)) = self.split_list(value) {
            return Some(format!("{before} {target} = {};", self.as_value(last)));
        }

        let choice = nested_choice(value)?;
        Some(format!(
            "if ({}) {{ {target} = {}; }} else {{ {target} = {}; }}",
            self.text(&choice.test),
            self.as_value(&choice.consequent),
            self.as_value(&choice.alternate)
        ))
    }

    /// `return a, b;` is `a; return b;`. `return void a;` is `a; return;`.
    /// `return a ? b : c ? d : e;` is `if (a) { return b; } return c ? d : e;`.
    fn returned(&self, value: &Expression<'a>) -> Option<String> {
        if let Some((before, last)) = self.split_list(value) {
            return Some(format!("{before} return {};", self.text(last)));
        }
        if let Expression::UnaryExpression(unary) = value
            && unary.operator.is_void()
            && !unary.argument.is_literal()
        {
            return Some(format!("{} return;", self.as_statement(&unary.argument)));
        }

        let choice = nested_choice(value)?;
        Some(format!(
            "if ({}) {{ return {}; }} return {};",
            self.text(&choice.test),
            self.text(&choice.consequent),
            self.text(&choice.alternate)
        ))
    }

    /// One `var` per value, with the names that get none listed a few at a time.
    /// `var x = (a, b);` is `a; var x = b;`.
    fn declaration(&self, declaration: &VariableDeclaration<'a>) -> Option<String> {
        if let [only] = declaration.declarations.as_slice() {
            let (before, last) = self.split_list(only.init.as_ref()?)?;
            let name = self.text(&only.id);
            return Some(format!("{before} var {name} = {};", self.as_value(last)));
        }

        let (plain, valued): (Vec<_>, Vec<_>) = declaration
            .declarations
            .iter()
            .partition(|declarator| declarator.init.is_none());
        let is_tidy = valued.is_empty() && plain.len() <= NAMES_PER_DECLARATION;
        if is_tidy || !declaration.kind.is_var() {
            return None;
        }

        let names: Vec<&str> = plain.into_iter().map(|each| self.text(each)).collect();
        let mut statements: Vec<String> = names
            .chunks(NAMES_PER_DECLARATION)
            .map(|names| format!("var {};", names.join(", ")))
            .collect();
        statements.extend(
            valued
                .into_iter()
                .map(|each| format!("var {};", self.text(each))),
        );
        Some(statements.join(" "))
    }

    fn text(&self, node: &impl GetSpan) -> &'a str {
        self.script.text(node.span())
    }

    /// An expression as what follows a `=`.
    fn as_value(&self, expression: &Expression) -> String {
        value_text(self.script, expression)
    }

    /// An expression as a statement of its own.
    fn as_statement(&self, expression: &Expression) -> String {
        let text = self.text(expression);
        let reads_as_declaration = ["{", "function", "class", "let"]
            .iter()
            .any(|start| text.starts_with(start));
        if reads_as_declaration {
            format!("({text});")
        } else {
            format!("{text};")
        }
    }

    fn as_statements(&self, expressions: &[Expression]) -> String {
        let statements: Vec<String> = expressions
            .iter()
            .map(|expression| self.as_statement(expression))
            .collect();
        statements.join(" ")
    }

    /// For the list `a, b, c`, the statements `a; b;` and the `c` it has as its value.
    fn split_list<'e>(
        &self,
        expression: &'e Expression<'a>,
    ) -> Option<(String, &'e Expression<'a>)> {
        let Expression::SequenceExpression(sequence) = expression else {
            return None;
        };
        let (last, before) = sequence.expressions.split_last()?;
        Some((self.as_statements(before), last))
    }

    /// A condition that holds exactly when `expression` does not.
    fn negated(&self, expression: &Expression) -> String {
        match expression {
            Expression::UnaryExpression(unary) if unary.operator.is_not() => {
                self.text(&unary.argument).to_string()
            }
            Expression::Identifier(_)
            | Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_)
            | Expression::CallExpression(_) => format!("!{}", self.text(expression)),
            expression => format!("!({})", self.text(expression)),
        }
    }
}

/// A choice with another choice as one of its outcomes.
fn nested_choice<'e, 'a>(expression: &'e Expression<'a>) -> Option<&'e ConditionalExpression<'a>> {
    let Expression::ConditionalExpression(choice) = expression else {
        return None;
    };
    let is_choice = |outcome: &Expression| matches!(outcome, Expression::ConditionalExpression(_));
    (is_choice(&choice.consequent) || is_choice(&choice.alternate)).then_some(choice)
}

#[cfg(test)]
mod tests {
    use crate::syntax::rewrite;

    use super::{ROUNDS, unpack_statements};

    fn unpacked(program: &str) -> String {
        let text = rewrite(program, unpack_statements, ROUNDS).unwrap();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn writes_lists_and_short_circuits_as_statements() {
        assert_eq!(
            unpacked("a(), b && c(), d || e();"),
            "a(); if (b) { c(); } if (!d) { e(); }"
        );
        assert_eq!(
            unpacked("a ? b() : (c(), d());"),
            "if (a) { b(); } else { c(); d(); }"
        );
    }

    #[test]
    fn writes_out_returns() {
        assert_eq!(
            unpacked("function f() { if (a) return b(), c; return void d(); }"),
            "function f() { if (a) { b(); return c; } d(); return; }"
        );
        assert_eq!(
            unpacked("function f() { return a ? 1 : b ? 2 : 3; }"),
            "function f() { if (a) { return 1; } return b ? 2 : 3; }"
        );
    }

    #[test]
    fn splits_declarations_and_hoists_what_runs_first() {
        assert_eq!(
            unpacked("var a, b = 1, c, d = (e(), 2); if (f(), g) h();"),
            "var a, c; var b = 1; e(); var d = 2; f(); if (g) { h(); }"
        );
    }

    #[test]
    fn braces_bodies_and_puts_the_positive_condition_first() {
        assert_eq!(
            unpacked("for (; a;) b(); for (var i = 0; i < 2; i++) c(); if (!d) e(); else f();"),
            "while (a) { b(); } for (var i = 0; i < 2; i++) { c(); } if (d) { f(); } else { e(); }"
        );
    }

    #[test]
    fn moves_declarations_the_loop_does_not_step_out_of_its_head() {
        assert_eq!(
            unpacked("for (var t = a(), i = 0, n = t.length; i < n; i++) { b(t[i]); }"),
            "var t = a(); for (var i = 0, n = t.length; i < n; i++) { b(t[i]); }"
        );
        assert_eq!(
            unpacked("for (var t = a(); t;) { t = t.next; }"),
            "var t = a(); while (t) { t = t.next; }"
        );
    }

    #[test]
    fn chains_an_if_that_is_alone_in_an_else() {
        assert_eq!(
            unpacked("if (a) { b(); } else { if (c) { d(); } else { e(); } }"),
            "if (a) { b(); } else if (c) { d(); } else { e(); }"
        );
    }

    #[test]
    fn writes_out_the_arms_of_a_chain_and_labeled_and_do_loops() {
        assert_eq!(
            unpacked("if (a) { b(); } else if (c) d(), e(); else f();"),
            "if (a) { b(); } else if (c) { d(); e(); } else { f(); }"
        );
        assert_eq!(
            unpacked("out: for (;;) a(); do b(); while (c);"),
            "out: for (;;) { a(); } do { b(); } while (c);"
        );
    }

    #[test]
    fn leaves_plain_statements_alone() {
        let program =
            "x = a ? 1 : 2; if (a) { b(); } else if (c) { d(); } var e = 1; o.p = (f(), 2);";
        assert_eq!(unpacked(program), program);
    }

    #[test]
    fn a_list_given_to_a_variable_keeps_its_last_value() {
        assert_eq!(
            unpacked("x = a ? (f(), 1) : c ? 2 : 3;"),
            "if (a) { f(); x = 1; } else { x = c ? 2 : 3; }"
        );
        assert_eq!(unpacked("x = (a(), (b(), c));"), "a(); b(); x = c;");
        assert_eq!(unpacked("var x = (a(), (b(), c));"), "a(); b(); var x = c;");
    }

    #[test]
    fn a_label_stays_on_its_loop() {
        assert_eq!(
            unpacked("out: inner: for (var t = a(), i = 0; i < t; i++) { continue out; }"),
            "var t = a(); out: inner: for (var i = 0; i < t; i++) { continue out; }"
        );
    }
}
