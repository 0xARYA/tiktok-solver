//! `strings[12]` becomes the string itself, and `object[strings[12]]` becomes `object.name`.

mod array;
mod cipher;

use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::span::{GetSpan, Span};

use crate::deobfuscate::indexed::{self, IndexedRead};
use crate::syntax::{Edits, Script, is_identifier, string_literal};
use array::StringArray;

pub fn inline(script: &Script) -> Edits {
    let mut edits = Edits::default();

    for strings in StringArray::all(script) {
        for read in indexed::reads(script, strings.variable).unwrap_or_default() {
            if let Some(text) = strings.entries.get(read.index) {
                inline_read(script, &read, text, &mut edits);
            }
        }
    }

    edits
}

fn inline_read(script: &Script, read: &IndexedRead, text: &str, edits: &mut Edits) {
    match script.semantic.nodes().parent_kind(read.node) {
        AstKind::ComputedMemberExpression(member)
            if member.expression.span() == read.member.span && can_be_dotted(member, text) =>
        {
            let name = indexed::spaced(script, member.span, &format!(".{text}"));
            edits.replace(brackets(script, member), name);
        }

        _ => edits.replace(read.member.span, string_literal(text)),
    }
}

fn can_be_dotted(member: &ComputedMemberExpression, key: &str) -> bool {
    let is_number = matches!(member.object, Expression::NumericLiteral(_));
    is_identifier(key) && !member.optional && !is_number
}

/// The `[key]` part of a member expression; its object may end in a parenthesis the tree leaves out.
fn brackets(script: &Script, member: &ComputedMemberExpression) -> Span {
    let object_end = member.object.span().end;
    let between = script.text(Span::new(object_end, member.expression.span().start));
    let opening = between.rfind('[').unwrap_or_default() as u32;

    Span::new(object_end + opening, member.span.end)
}
