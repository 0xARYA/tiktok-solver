//! Blank lines between groups of statements.
//!
//! A statement that spans several lines stands apart, as do nested functions, the opening
//! declarations of a function, and the statement a block leaves by.

use crate::syntax::{Edits, Script};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use super::line_start;

/// A final `return` after fewer statements than this stays attached to them.
const SHORT_BLOCK: usize = 3;

pub fn space_out(script: &Script) -> Edits {
    let mut pass = Layout {
        script,
        edits: Edits::default(),
    };
    pass.separate_groups(&script.program.body);
    pass.visit_program(script.program);
    pass.edits
}

struct Layout<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    /// The `var` statements a function opens with.
    Declarations,
    Function,
    /// Anything that spans several lines.
    Block,
    /// `return`, `throw`, `break` or `continue`.
    Exit,
    Line,
}

impl<'a> Visit<'a> for Layout<'_, 'a> {
    fn visit_function_body(&mut self, body: &FunctionBody<'a>) {
        self.separate_groups(&body.statements);
        walk::walk_function_body(self, body);
    }

    fn visit_block_statement(&mut self, block: &BlockStatement<'a>) {
        self.separate_groups(&block.body);
        walk::walk_block_statement(self, block);
    }
}

impl Layout<'_, '_> {
    fn separate_groups(&mut self, statements: &[Statement]) {
        let mut is_opening = true;
        let mut previous = None;

        for statement in statements {
            is_opening &= matches!(statement, Statement::VariableDeclaration(_));
            let group = self.group(statement, is_opening);

            let stands_apart = match (previous, group) {
                (None, _) => false,
                (Some(Group::Line), Group::Line) => false,
                (Some(Group::Declarations), Group::Declarations) => false,
                (Some(Group::Line), Group::Exit) => statements.len() > SHORT_BLOCK,
                _ => true,
            };
            if stands_apart {
                self.blank_line_before(statement.span());
            }

            previous = Some(group);
        }
    }

    fn group(&self, statement: &Statement, is_opening: bool) -> Group {
        let spans_lines = self.script.text(statement.span()).contains('\n');
        match statement {
            Statement::FunctionDeclaration(_) => Group::Function,
            Statement::VariableDeclaration(_) if is_opening => Group::Declarations,
            _ if spans_lines => Group::Block,
            statement if statement.is_jump_statement() => Group::Exit,
            _ => Group::Line,
        }
    }

    /// Opens a line above the statement, and above the comment lines that belong to it.
    fn blank_line_before(&mut self, statement: Span) {
        let source = self.script.source;
        let mut line = line_start(source, statement.start as usize);

        while line > 0 {
            let above = line_start(source, line - 1);
            if !source[above..line].trim_start().starts_with("//") {
                break;
            }
            line = above;
        }

        self.edits.replace(Span::empty(line as u32), "\n");
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::space_out;

    #[test]
    fn separates_declarations_blocks_functions_and_the_final_return() {
        let program = "function f(a) {\n  var b;\n  function g() {\n    return 1;\n  }\n  b = g();\n  a += b;\n  if (a) {\n    b = 2;\n  }\n  a += 1;\n  return a;\n}\n";
        let expected = "function f(a) {\n  var b;\n\n  function g() {\n    return 1;\n  }\n\n  b = g();\n  a += b;\n\n  if (a) {\n    b = 2;\n  }\n\n  a += 1;\n\n  return a;\n}\n";
        assert_eq!(once(program, space_out), expected);
    }

    #[test]
    fn keeps_a_comment_with_the_statement_under_it() {
        let program = "function f(a) {\n  a += 1;\n  // note\n  if (a) {\n    g();\n  }\n}\n";
        let expected = "function f(a) {\n  a += 1;\n\n  // note\n  if (a) {\n    g();\n  }\n}\n";
        assert_eq!(once(program, space_out), expected);
    }
}
