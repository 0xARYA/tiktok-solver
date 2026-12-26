//! Rewrites of the printed program as a whole.

mod aliases;
mod assignments;
mod calls;
mod comparisons;
mod compound;
mod declarations;
mod initializers;
mod layout;
mod names;
mod noops;
mod parameters;
mod returns;
mod spelling;
mod statements;
mod unbox;
mod unused;
mod wrappers;
mod wrapping;

use crate::error::Result;
use crate::syntax::{Edits, Pass, Script, binding_symbol, format, rewrite};
use oxc::ast::ast::{Expression, VariableDeclaration};
use oxc::semantic::{ScopeId, SymbolId};
use oxc::span::GetSpan;

/// Passes over the unboxed program that make it read like written code, and how often each may run.
/// Each one keeps what the program does and only changes how it says it.
const POLISH: &[(Pass, usize)] = &[
    (calls::bare_calls, 1),
    (returns::plain_returns, 1),
    (parameters::name_parameters, 1),
    (wrappers::use_functions_directly, 1),
    (initializers::drop_redundant_initializers, 1),
    (unused::drop_unused_variables, 1),
    // Aliases are assigned in comma lists, which have to be statements before they can be seen.
    (statements::unpack_statements, statements::ROUNDS),
    (aliases::call_functions_by_name, 1),
    (unused::drop_unused_variables, 1),
    (noops::drop_noops, 1),
    (spelling::spell_out_literals, 1),
    (comparisons::constants_on_the_right, comparisons::ROUNDS),
    (compound::compound_assignments, 1),
    (declarations::declare_at_first_assignment, 1),
    (names::name_after_property, 1),
];

/// The program as the structurer printed it, written the way a person would.
pub fn write_out(program: &str) -> Result<String> {
    let unboxed = rewrite(program, unbox::unbox, 1)?;

    // Spans in the formatted text are free of grouping parentheses, which the later rewrites rely on.
    let mut program = format(&unboxed)?;
    for (pass, rounds) in POLISH {
        program = rewrite(&program, *pass, *rounds)?;
    }

    let program = format(&program)?;
    let program = rewrite(&program, wrapping::wrap_long_lines, wrapping::ROUNDS)?;
    rewrite(&program, layout::space_out, 1)
}

/// `undefined` or `void 0`
fn is_undefined(expression: &Expression) -> bool {
    expression.is_undefined() || expression.is_void_0()
}

/// The text of an expression that is to follow a `=`. The span of a list leaves out the
/// parentheses it needs there.
fn value_text(script: &Script, expression: &Expression) -> String {
    let text = script.text(expression.span());
    match expression {
        Expression::SequenceExpression(_) => format!("({text})"),
        _ => text.to_string(),
    }
}

/// Whether `scope` is `outer` or lies inside it.
fn is_within_scope(script: &Script, scope: ScopeId, outer: ScopeId) -> bool {
    script
        .semantic
        .scoping()
        .scope_ancestors(scope)
        .any(|scope| scope == outer)
}

/// Deletes the declarators of the variables `is_removed` picks.
fn remove_variables(
    edits: &mut Edits,
    declaration: &VariableDeclaration,
    is_removed: impl Fn(SymbolId) -> bool,
) {
    let removed: Vec<bool> = declaration
        .declarations
        .iter()
        .map(|declarator| binding_symbol(&declarator.id).is_some_and(&is_removed))
        .collect();
    edits.remove_declarators(declaration, &removed);
}

/// Where the line that holds `position` starts.
fn line_start(source: &str, position: usize) -> usize {
    source[..position]
        .rfind('\n')
        .map_or(0, |newline| newline + 1)
}

/// What a pass makes of a program in one round.
#[cfg(test)]
fn once(program: &str, pass: Pass) -> String {
    rewrite(program, pass, 1).unwrap()
}
