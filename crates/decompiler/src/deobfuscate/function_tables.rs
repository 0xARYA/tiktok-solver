//! `table = [function () {...}, ...]; ... table[1]()` becomes one variable per function.

use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::span::{GetSpan, Span};

use crate::deobfuscate::indexed::{self, IndexedRead};
use crate::syntax::{Edits, Script, binding_name, binding_symbol};

pub fn split(script: &Script) -> Edits {
    let mut edits = Edits::default();

    for node in script.semantic.nodes().iter() {
        if let AstKind::VariableDeclarator(declarator) = node.kind()
            && let Some(table) = FunctionTable::read(script, declarator)
        {
            table.split(script, &mut edits);
        }
    }

    edits
}

struct FunctionTable<'a> {
    name: &'a str,
    declarator: Span,
    functions: Vec<Span>,
    reads: Vec<IndexedRead<'a>>,
}

impl<'a> FunctionTable<'a> {
    fn read(script: &Script<'a>, declarator: &'a VariableDeclarator<'a>) -> Option<Self> {
        let Some(Expression::ArrayExpression(array)) = &declarator.init else {
            return None;
        };

        let functions: Vec<Span> = array
            .elements
            .iter()
            .map(|element| match element {
                ArrayExpressionElement::FunctionExpression(function) => Some(function.span),
                _ => None,
            })
            .collect::<Option<_>>()?;

        let variable = binding_symbol(&declarator.id)?;
        let reads = indexed::reads(script, variable)?;

        let is_replaceable = |read: &IndexedRead| {
            functions
                .get(read.index)
                .is_some_and(|function| !receives_table(script, read, *function))
        };
        let can_be_split = !functions.is_empty()
            && !script.is_reassigned(variable)
            && reads.iter().all(is_replaceable);

        let table = Self {
            name: binding_name(&declarator.id)?,
            declarator: declarator.span,
            functions,
            reads,
        };
        (can_be_split && !table.has_taken_name(script)).then_some(table)
    }

    fn has_taken_name(&self, script: &Script) -> bool {
        let scoping = script.semantic.scoping();
        (0..self.functions.len()).any(|index| {
            let name = self.function_name(index);
            scoping.symbol_names().any(|taken| taken == name)
                || scoping
                    .root_unresolved_references()
                    .contains_key(name.as_str())
        })
    }

    fn split(&self, script: &Script, edits: &mut Edits) {
        let mut previous_end = self.declarator.start;

        for (index, function) in self.functions.iter().enumerate() {
            let separator = if index == 0 { "" } else { "," };
            let assignment = format!("{separator}{}=", self.function_name(index));
            edits.replace(Span::new(previous_end, function.start), assignment);

            previous_end = function.end;
        }
        edits.delete(Span::new(previous_end, self.declarator.end));

        for read in &self.reads {
            let name = indexed::spaced(script, read.member.span, &self.function_name(read.index));
            edits.replace(read.member.span, name);
        }
    }

    fn function_name(&self, index: usize) -> String {
        format!("{}_{index}", self.name)
    }
}

/// `table[1]()` passes the table as `this`, which matters to a function that mentions `this`.
fn receives_table(script: &Script, read: &IndexedRead, function: Span) -> bool {
    let nodes = script.semantic.nodes();

    let is_callee = match nodes.parent_kind(read.node) {
        AstKind::CallExpression(call) => call.callee.span() == read.member.span,
        _ => false,
    };
    let mut mentions = nodes.iter().filter_map(|node| match node.kind() {
        AstKind::ThisExpression(this) => Some(this.span),
        _ => None,
    });

    is_callee && mentions.any(|this| function.contains_inclusive(this))
}
