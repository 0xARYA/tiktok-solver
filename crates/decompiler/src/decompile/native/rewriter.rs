use std::collections::BTreeSet;
use std::ops::Range;

use crate::disassemble::function_label;
use crate::extract::Role;
use crate::lift::names::{CLOSURE, FRAME, FRAME_PARENT, FRAME_REGISTERS};
use crate::lift::registers;
use crate::syntax::{Edits, Script, binding_name, is_named};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

use crate::decompile::scope::{Scope, closure};

pub struct Rewriter<'s, 'a> {
    pub script: &'s Script<'a>,
    pub scope: Scope<'s>,
    pub edits: Edits,
    /// The variables of this function's registers the body names.
    pub used: BTreeSet<String>,
    /// The variables of the boxed registers the body creates in a loop.
    pub boxes: Vec<String>,
    /// How many functions deep inside the handler the visit is.
    pub function_depth: u32,
    /// How many loops deep inside the handler the visit is, whichever function they are in.
    pub loop_depth: u32,
    /// The first thing that could not be rewritten, and why.
    pub failure: Option<String>,
}

impl Rewriter<'_, '_> {
    /// The variable for `frame.parent...regs[register]`.
    fn register(&mut self, depth: u32, register: u32) -> Option<String> {
        let name = self.scope.ancestor(depth)?.variable(register);
        if depth == 0 {
            self.used.insert(name.clone());
        }
        Some(name)
    }

    fn fail(&mut self, reason: &str, span: Span) {
        let context: String = self.script.text(span).chars().take(60).collect();
        self.failure.get_or_insert(format!("{reason}: {context}"));
    }
}

impl<'a> Visit<'a> for Rewriter<'_, 'a> {
    fn visit_computed_member_expression(&mut self, member: &ComputedMemberExpression<'a>) {
        let Some(depth) = registers_depth(&member.object) else {
            return walk::walk_computed_member_expression(self, member);
        };

        let variable = match &member.expression {
            Expression::NumericLiteral(index) => self.register(depth, index.value as u32),
            _ => None,
        };
        match variable {
            Some(name) => self.edits.replace(member.span, name),
            None => self.fail("register index is not a literal", member.span),
        }
    }

    fn visit_statement(&mut self, statement: &Statement<'a>) {
        let is_loop = matches!(
            statement,
            Statement::ForStatement(_)
                | Statement::ForInStatement(_)
                | Statement::ForOfStatement(_)
                | Statement::WhileStatement(_)
                | Statement::DoWhileStatement(_)
        );
        self.loop_depth += u32::from(is_loop);
        walk::walk_statement(self, statement);
        self.loop_depth -= u32::from(is_loop);
    }

    /// `for (...; i < high; i++) frame.regs[i] = { v: void 0 };` creates boxes; they are declared instead.
    fn visit_for_statement(&mut self, statement: &ForStatement<'a>) {
        let Some(registers) = boxing_loop(statement) else {
            return walk::walk_for_statement(self, statement);
        };

        let boxes = registers.map(|register| self.scope.variable(register));
        self.boxes.extend(boxes);
        self.edits.replace(statement.body.span(), ";");

        if let Some(init) = &statement.init {
            self.visit_for_statement_init(init);
        }
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        let enters_from_here = matches!(call.arguments.get(1), Some(Argument::Identifier(parent)) if parent.name == FRAME);
        let is_entry = is_named(&call.callee, Role::Enter.name()) && enters_from_here;
        if !is_entry && !is_named(&call.callee, CLOSURE) {
            return walk::walk_call_expression(self, call);
        }

        let Some(Argument::NumericLiteral(address)) = call.arguments.first() else {
            return self.fail("entry point is not a literal", call.span);
        };
        let entry = address.value as u32;
        let runs_once = self.function_depth == 0 && self.loop_depth == 0;
        let replacement = if is_entry {
            format!("{}.apply(this, arguments)", function_label(entry))
        } else if runs_once {
            function_label(entry)
        } else {
            closure(entry)
        };
        self.edits.replace(call.span, replacement);
    }

    /// A handler's `return` only ends the handler; the function's result is the return register.
    fn visit_return_statement(&mut self, statement: &ReturnStatement<'a>) {
        if self.function_depth == 0 {
            let result = format!("r{}", registers::RETURN);
            match &statement.argument {
                Some(argument) => {
                    let before = Span::new(statement.span.start, argument.span().start);
                    let after = Span::empty(argument.span().end);
                    self.edits.replace(before, "return (");
                    self.edits.replace(after, format!(", {result})"));
                }
                None => {
                    let replacement = format!("return {result};");
                    self.edits.replace(statement.span, replacement);
                }
            }
        }
        walk::walk_return_statement(self, statement);
    }

    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        self.function_depth += 1;
        walk::walk_function(self, function, flags);
        self.function_depth -= 1;
    }

    fn visit_arrow_function_expression(&mut self, arrow: &ArrowFunctionExpression<'a>) {
        self.function_depth += 1;
        walk::walk_arrow_function_expression(self, arrow);
        self.function_depth -= 1;
    }

    /// The frame is only known inside the forms above, which do not visit it.
    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        if identifier.name == FRAME {
            self.fail(
                "frame is used in a way the rewriter does not know",
                identifier.span,
            );
        }
    }
}

/// `frame.regs` gives 0, `frame.parent.regs` gives 1, and so on.
fn registers_depth(expression: &Expression) -> Option<u32> {
    match expression {
        Expression::StaticMemberExpression(registers)
            if registers.property.name == FRAME_REGISTERS =>
        {
            frame_depth(&registers.object)
        }
        _ => None,
    }
}

fn frame_depth(expression: &Expression) -> Option<u32> {
    match expression {
        Expression::Identifier(frame) if frame.name == FRAME => Some(0),
        Expression::StaticMemberExpression(parent) if parent.property.name == FRAME_PARENT => {
            Some(frame_depth(&parent.object)? + 1)
        }
        _ => None,
    }
}

/// The registers a boxing loop covers.
fn boxing_loop(statement: &ForStatement) -> Option<Range<u32>> {
    let Statement::ExpressionStatement(body) = &statement.body else {
        return None;
    };
    let Expression::AssignmentExpression(store) = &body.expression else {
        return None;
    };
    let AssignmentTarget::ComputedMemberExpression(target) = &store.left else {
        return None;
    };
    let Expression::Identifier(counter) = &target.expression else {
        return None;
    };
    let boxes_own_register = registers_depth(&target.object) == Some(0)
        && matches!(store.right, Expression::ObjectExpression(_));

    let Some(ForStatementInit::VariableDeclaration(declaration)) = &statement.init else {
        return None;
    };
    let start = declaration
        .declarations
        .iter()
        .find(|declarator| binding_name(&declarator.id) == Some(counter.name.as_str()))?;
    let Some(Expression::NumericLiteral(low)) = &start.init else {
        return None;
    };

    let Some(Expression::BinaryExpression(test)) = &statement.test else {
        return None;
    };
    let Expression::NumericLiteral(high) = &test.right else {
        return None;
    };
    let counts_up_to_high = test.operator == BinaryOperator::LessThan;

    (boxes_own_register && counts_up_to_high).then_some(low.value as u32..high.value as u32)
}
