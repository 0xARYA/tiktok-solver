use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use super::frames::Frames;
use crate::error::Result;
use crate::extract::image::{HandlerSource, Width};
use crate::extract::locate::{Layout, Role, helpers};
use crate::extract::names;
use crate::syntax::{Edits, Regions, Script, binding_symbol};

/// Rewrites one handler: operand reads become `__opN__`, register helpers become `REG[...]`,
/// the dispatcher's object becomes `frame`, and every outer name takes its role name.
pub fn rewrite<'a>(
    script: &Script<'a>,
    layout: &Layout<'a>,
    handler: &Function<'a>,
) -> Result<HandlerSource> {
    let body = handler.body.as_ref().expect("handler has a body");

    let mut rewriter = Rewriter {
        script,
        layout,
        frames: Frames::of(script, layout.dispatcher.fields.parent, handler),
        regions: Regions::of_function_body(body),
        edits: Edits::default(),
        operands: Vec::new(),
        has_conditional_operand: false,
        logical_depth: 0,
    };
    rewriter.visit_function_body(body);

    let inside_braces = body.span.shrink(1);
    Ok(HandlerSource {
        operands: rewriter.operands,
        body: rewriter.edits.apply(script.source, inside_braces)?,
        problem: rewriter
            .has_conditional_operand
            .then(|| "an operand is read conditionally".to_string()),
    })
}

struct Rewriter<'s, 'a> {
    script: &'s Script<'a>,
    layout: &'s Layout<'a>,
    frames: Frames<'s, 'a>,
    regions: Regions,
    edits: Edits,
    operands: Vec<Width>,
    has_conditional_operand: bool,
    /// How many logical expressions surround the current node.
    logical_depth: u32,
}

impl<'a> Rewriter<'_, 'a> {
    /// The role of a called helper, whether named or written out in place.
    fn role(&self, callee: &Expression) -> Option<Role> {
        match callee {
            Expression::Identifier(identifier) => self
                .layout
                .roles
                .get(&self.script.symbol(identifier)?)
                .copied(),
            Expression::FunctionExpression(inlined) => {
                helpers::classify(self.script, inlined, &self.layout.dispatcher)
            }
            _ => None,
        }
    }

    fn acts_on_current_frame(&self, call: &CallExpression) -> bool {
        call.arguments
            .first()
            .and_then(Argument::as_expression)
            .is_some_and(|frame| self.frames.is_current(frame))
    }

    fn replace_operand(&mut self, call: &CallExpression, width: Width) {
        let placeholder = names::operand(self.operands.len());
        self.edits.replace(call.span, placeholder);
        self.operands.push(width);
        self.has_conditional_operand |= self.regions.is_conditional(call.span);
    }

    /// Puts the pieces around the arguments from `first` on, in place of the rest of the call.
    fn splice(&mut self, call: &CallExpression<'a>, first: usize, pieces: &[&str]) {
        let arguments = &call.arguments[first..];

        let mut cursor = call.span.start;
        for (argument, piece) in arguments.iter().zip(pieces) {
            self.edits
                .replace(Span::new(cursor, argument.span().start), *piece);
            cursor = argument.span().end;
        }
        self.edits
            .replace(Span::new(cursor, call.span.end), pieces[arguments.len()]);

        for argument in arguments {
            self.visit_argument(argument);
        }
    }
}

impl<'a> Visit<'a> for Rewriter<'_, 'a> {
    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        let Some(symbol) = self.script.symbol(identifier) else {
            return;
        };

        if self.frames.is_current_name(symbol) {
            self.edits.replace(identifier.span, names::FRAME);
        } else if let Some(role) = self.layout.roles.get(&symbol) {
            self.edits.replace(identifier.span, role.name());
        } else if let Some(name) = self.layout.state.get(&symbol) {
            self.edits.replace(identifier.span, name.as_str());
        }
    }

    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if self.frames.is_frame(&member.object)
            && let Some(name) = self
                .layout
                .dispatcher
                .fields
                .stable_name(&member.property.name)
        {
            self.edits.replace(member.property.span, name);
        }

        walk::walk_static_member_expression(self, member);
    }

    /// Declarations that only alias the frame disappear.
    fn visit_variable_declaration(&mut self, declaration: &VariableDeclaration<'a>) {
        let is_alias = |declarator: &VariableDeclarator| {
            binding_symbol(&declarator.id).is_some_and(|symbol| self.frames.is_current_name(symbol))
        };
        let removed: Vec<bool> = declaration.declarations.iter().map(is_alias).collect();
        self.edits.remove_declarators(declaration, &removed);

        for (declarator, is_removed) in declaration.declarations.iter().zip(removed) {
            if !is_removed {
                self.visit_variable_declarator(declarator);
            }
        }
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if self.frames.is_alias(assignment) {
            self.edits.replace(assignment.span, names::FRAME);
        } else {
            walk::walk_assignment_expression(self, assignment);
        }
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        let on_frame = self.acts_on_current_frame(call);
        let register = format!("{}[", names::REGISTERS);
        let raw_register = format!(".{}[", names::FRAME_REGISTERS);

        // An assignment standing where the helper call stood needs parentheses only as a logical operand.
        let (open, close) = if self.logical_depth > 0 {
            ("(", ")")
        } else {
            ("", "")
        };

        match (self.role(&call.callee), call.arguments.len()) {
            (Some(Role::Operand(width)), 1) => self.replace_operand(call, width),
            (Some(Role::Read), 2) if on_frame => self.splice(call, 1, &[&register, "]"]),
            (Some(Role::Write), 3) if on_frame => {
                self.splice(call, 1, &[&format!("{open}{register}"), "] = ", close])
            }
            (Some(Role::PostIncrement), 2) if on_frame => self.splice(call, 1, &[&register, "]++"]),
            (Some(Role::PostDecrement), 2) if on_frame => self.splice(call, 1, &[&register, "]--"]),
            (Some(Role::RawRead), 2) => self.splice(call, 0, &["", &raw_register, "]"]),
            (Some(Role::RawWrite), 3) => {
                self.splice(call, 0, &[open, &raw_register, "] = ", close])
            }
            _ => walk::walk_call_expression(self, call),
        }
    }

    fn visit_logical_expression(&mut self, logical: &LogicalExpression<'a>) {
        self.logical_depth += 1;
        walk::walk_logical_expression(self, logical);
        self.logical_depth -= 1;
    }
}
