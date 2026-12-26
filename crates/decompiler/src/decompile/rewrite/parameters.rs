//! Gives functions named parameters where they only read `arguments[n]` on entry.
//!
//! A bytecode function starts by copying its arguments into registers; a native body copies
//! `arguments` into a variable and indexes that. Either way the copies are the parameters.

use std::collections::{BTreeMap, BTreeSet};

use crate::syntax::{Edits, Script, binding_symbol, is_named};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::semantic::SymbolId;
use oxc::span::{GetSpan, Span};
use oxc::syntax::scope::ScopeFlags;

use super::assignments::plain_assignment;
use super::remove_variables;

const ARGUMENTS: &str = "arguments";

pub fn name_parameters(script: &Script) -> Edits {
    let mut pass = Parameters {
        script,
        edits: Edits::default(),
    };
    pass.visit_program(script.program);
    pass.edits
}

struct Parameters<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for Parameters<'_, 'a> {
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        if function.params.items.is_empty()
            && let Some(body) = &function.body
            && let Some(entry) = Entry::read(self.script, body)
        {
            self.turn_copies_into_parameters(function, body, &entry);
        }
        walk::walk_function(self, function, flags);
    }
}

impl Parameters<'_, '_> {
    /// Does nothing where the function could see the difference.
    ///
    /// A parameter and `arguments[n]` are one cell, which the copies were not. That only shows
    /// when one of the two is written, so beyond the copies `arguments` may be read
    /// (`arguments.length`, `arguments[n]`) as long as no parameter is ever assigned again.
    fn turn_copies_into_parameters(
        &mut self,
        function: &Function,
        body: &FunctionBody,
        entry: &Entry,
    ) {
        let others = entry.other_mentions(self.script, body);
        let is_safe = others.is_empty()
            || (are_plain_reads(&others, body) && entry.keeps_its_values(self.script));
        if !is_safe {
            return;
        }

        let names = entry.names(self.script).join(", ");
        self.edits
            .replace(function.params.span, format!("({names})"));

        // A copy of `arguments` that is still read stays; a later pass drops it once nothing names it.
        let alias = entry.alias.filter(|_| others.is_empty());
        let moved: BTreeSet<SymbolId> = entry.parameters.values().copied().chain(alias).collect();
        for statement in &body.statements {
            if let Statement::VariableDeclaration(declaration) = statement {
                remove_variables(&mut self.edits, declaration, |variable| {
                    moved.contains(&variable)
                });
            }
        }
        for copy in entry.copies.values() {
            self.edits.delete(*copy);
        }
    }
}

/// What a function does with its arguments before anything else.
#[derive(Default)]
struct Entry {
    /// The variable holding `arguments`, when the function copies it.
    alias: Option<SymbolId>,
    /// The variable each argument index is copied into.
    parameters: BTreeMap<u32, SymbolId>,
    /// The parameters filled by a statement rather than by their declaration, and that statement.
    copies: BTreeMap<SymbolId, Span>,
    /// Every place the copies name `arguments` or its alias.
    reads: BTreeSet<Span>,
}

impl Entry {
    fn read(script: &Script, body: &FunctionBody) -> Option<Self> {
        let mut entry = Self::default();
        for statement in &body.statements {
            let is_entry_code = match statement {
                Statement::FunctionDeclaration(_) => true,
                Statement::VariableDeclaration(declaration) => declaration
                    .declarations
                    .iter()
                    .all(|declarator| entry.declarator(script, declarator)),
                Statement::ExpressionStatement(copy) => entry.assignment(script, copy),
                _ => false,
            };
            if !is_entry_code {
                break;
            }
        }

        (!entry.parameters.is_empty()).then_some(entry)
    }

    /// `x`, `x = this`, `x = arguments` or `x = arguments[n]`
    fn declarator(&mut self, script: &Script, declarator: &VariableDeclarator) -> bool {
        let Some(variable) = binding_symbol(&declarator.id) else {
            return false;
        };
        match &declarator.init {
            None | Some(Expression::ThisExpression(_)) => true,
            Some(value) if is_named(value, ARGUMENTS) && self.alias.is_none() => {
                self.alias = Some(variable);
                self.reads.insert(value.span());
                true
            }
            Some(value) => self.copy(script, variable, value),
        }
    }

    /// `x = arguments[n];` for a variable of this function declared without a value.
    fn assignment(&mut self, script: &Script, statement: &ExpressionStatement) -> bool {
        let Expression::AssignmentExpression(assignment) = &statement.expression else {
            return false;
        };
        let Some((variable, value)) = plain_assignment(script, assignment) else {
            return false;
        };
        let is_declared_without_value = matches!(
            script.semantic.symbol_declaration(variable).kind(),
            AstKind::VariableDeclarator(declarator) if declarator.init.is_none()
        );

        let is_copy = is_declared_without_value && self.copy(script, variable, value);
        if is_copy {
            self.copies.insert(variable, statement.span);
        }
        is_copy
    }

    /// Records `variable = arguments[n]`, once per index and per variable.
    fn copy(&mut self, script: &Script, variable: SymbolId, value: &Expression) -> bool {
        let Expression::ComputedMemberExpression(member) = value else {
            return false;
        };
        let Expression::NumericLiteral(index) = &member.expression else {
            return false;
        };
        let Expression::Identifier(object) = &member.object else {
            return false;
        };

        let is_alias = self.alias.is_some() && script.symbol(object) == self.alias;
        let is_arguments = object.name == ARGUMENTS || is_alias;
        let index = index.value as u32;
        let is_new = self
            .parameters
            .iter()
            .all(|(known, parameter)| *known != index && *parameter != variable);
        if !is_arguments || !is_new {
            return false;
        }

        self.parameters.insert(index, variable);
        self.reads.insert(object.span);
        true
    }

    /// Where the function names `arguments` or its alias apart from the copies.
    fn other_mentions(&self, script: &Script, body: &FunctionBody) -> Vec<Span> {
        let mut own = OwnArguments::default();
        own.visit_function_body(body);

        let semantic = &script.semantic;
        let of_alias = self
            .alias
            .into_iter()
            .flat_map(|alias| semantic.symbol_references(alias))
            .map(|reference| semantic.reference_span(reference));

        own.mentions
            .into_iter()
            .chain(of_alias)
            .filter(|mention| !self.reads.contains(mention))
            .collect()
    }

    /// Whether each parameter is written once at most: by the copy that fills it.
    fn keeps_its_values(&self, script: &Script) -> bool {
        self.parameters.values().all(|parameter| {
            let writes = script
                .semantic
                .symbol_references(*parameter)
                .filter(|reference| reference.is_write())
                .count();
            writes <= usize::from(self.copies.contains_key(parameter))
        })
    }

    /// The name of each parameter, those the function never reads included.
    fn names(&self, script: &Script) -> Vec<String> {
        let count = self.parameters.keys().max().map_or(0, |last| last + 1);
        (0..count)
            .map(|index| match self.parameters.get(&index) {
                Some(parameter) => script
                    .semantic
                    .scoping()
                    .symbol_name(*parameter)
                    .to_string(),
                None => format!("_unused{index}"),
            })
            .collect()
    }
}

/// Where a function body names its own `arguments`: not inside the functions nested in it,
/// except arrow functions, which have none of their own.
#[derive(Default)]
struct OwnArguments {
    mentions: Vec<Span>,
}

impl<'a> Visit<'a> for OwnArguments {
    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        if identifier.name == ARGUMENTS {
            self.mentions.push(identifier.span);
        }
    }

    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}
}

/// Whether every one of these mentions of `arguments` only reads from it.
fn are_plain_reads(mentions: &[Span], body: &FunctionBody) -> bool {
    let mut reads = PlainReads { mentions, count: 0 };
    reads.visit_function_body(body);
    reads.count == mentions.len()
}

/// Counts the mentions of `arguments` in `x.length` or `x[n]`, not as the target of a write.
struct PlainReads<'s> {
    mentions: &'s [Span],
    count: usize,
}

impl PlainReads<'_> {
    fn is_mention(&self, object: &Expression) -> bool {
        matches!(object, Expression::Identifier(identifier) if self.mentions.contains(&identifier.span))
    }
}

impl<'a> Visit<'a> for PlainReads<'_> {
    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        let reads_length = member.property.name == "length" && self.is_mention(&member.object);
        self.count += usize::from(reads_length);
        walk::walk_static_member_expression(self, member);
    }

    fn visit_computed_member_expression(&mut self, member: &ComputedMemberExpression<'a>) {
        let reads_index = member.expression.is_literal() && self.is_mention(&member.object);
        self.count += usize::from(reads_index);
        walk::walk_computed_member_expression(self, member);
    }

    /// A member that is written to is visited here and not as an expression, so it is not counted.
    fn visit_assignment_target(&mut self, _: &AssignmentTarget<'a>) {}

    fn visit_update_expression(&mut self, _: &UpdateExpression<'a>) {}

    fn visit_unary_expression(&mut self, unary: &UnaryExpression<'a>) {
        if !unary.operator.is_delete() {
            walk::walk_unary_expression(self, unary);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::name_parameters;

    #[test]
    fn names_the_registers_arguments_are_copied_into() {
        let program = "function f() { var r7, r8, v9_1; function g() {} r8 = arguments[0]; v9_1 = arguments[2]; return r8 + v9_1; }";
        let expected =
            "function f(r8, _unused1, v9_1) { var r7; function g() {}   return r8 + v9_1; }";
        assert_eq!(once(program, name_parameters), expected);
    }

    #[test]
    fn names_the_locals_a_copy_of_arguments_is_read_into() {
        let program =
            "function f() { var r4, r6 = arguments; var t = r6[0], r = r6[1]; return t(r); }";
        let expected = "function f(t, r) { var r4;  return t(r); }";
        assert_eq!(once(program, name_parameters), expected);
    }

    #[test]
    fn keeps_a_copy_of_arguments_that_is_still_read() {
        let program =
            "function f() { var r6 = arguments; var t = r6[0], n = r6.length; return t + n; }";
        let expected = "function f(t) { var r6 = arguments; var n = r6.length; return t + n; }";
        assert_eq!(once(program, name_parameters), expected);
    }

    #[test]
    fn leaves_a_function_that_hands_arguments_on_or_writes_a_parameter() {
        let passes =
            "function f() { var r8; r8 = arguments[0]; return g.apply(this, arguments) + r8; }";
        assert_eq!(once(passes, name_parameters), passes);

        let writes = "function f() { var r8; r8 = arguments[0]; r8 = r8 + 1; return arguments.length + r8; }";
        assert_eq!(once(writes, name_parameters), writes);
    }

    #[test]
    fn leaves_reads_of_another_array_alone() {
        let program =
            "function f() { var r6 = arguments; var t = TABLE[0], r = r6[0]; return t + r; }";
        assert_eq!(once(program, name_parameters), program);
    }
}
