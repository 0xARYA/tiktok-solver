//! Names a register variable after the property it always holds.
//!
//! `var r7 = v936_3.coreTiming;` with every later assignment also reading `.coreTiming` reads
//! better as `var coreTiming = v936_3.coreTiming;`. The name is cosmetic, so the only way it
//! could change behaviour is by shadowing something: a name is used only when it appears nowhere
//! else in the program as an identifier, and for two variables only where neither can hide the other.

use std::collections::{BTreeMap, BTreeSet};

use crate::syntax::{Edits, Script, is_identifier, is_reserved_word};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::SymbolId;
use oxc::span::GetSpan;

use super::assignments::value_assigned_to;
use super::is_within_scope;

/// Words that some code may not use as a name, though the language does not reserve them.
const DELICATE: [&str; 6] = ["arguments", "eval", "let", "static", "yield", "await"];
/// Property names that make poor variable names.
const UNHELPFUL: [&str; 6] = [
    "length",
    "prototype",
    "constructor",
    "name",
    "value",
    "data",
];
const MIN_LENGTH: usize = 3;

pub fn name_after_property(script: &Script) -> Edits {
    let scoping = script.semantic.scoping();
    let taken = all_identifier_names(script);

    let mut edits = Edits::default();
    let mut given: BTreeMap<&str, Vec<SymbolId>> = BTreeMap::new();
    for symbol in scoping.symbol_ids() {
        if !is_register(scoping.symbol_name(symbol)) {
            continue;
        }
        let Some(name) = held_property(script, symbol)
            .filter(|name| is_good_name(name) && !taken.contains(name))
        else {
            continue;
        };

        let namesakes = given.entry(name).or_default();
        let clashes = namesakes
            .iter()
            .any(|other| hides(script, symbol, *other) || hides(script, *other, symbol));
        if !clashes {
            namesakes.push(symbol);
            rename(script, symbol, name, &mut edits);
        }
    }
    edits
}

fn all_identifier_names<'a>(script: &Script<'a>) -> BTreeSet<&'a str> {
    script
        .semantic
        .nodes()
        .iter()
        .filter_map(|node| match node.kind() {
            AstKind::IdentifierReference(identifier) => Some(identifier.name.as_str()),
            AstKind::BindingIdentifier(identifier) => Some(identifier.name.as_str()),
            _ => None,
        })
        .collect()
}

/// `r<register>`, or `v<register>_<function>` for one that was in a box.
fn is_register(name: &str) -> bool {
    name.strip_prefix(['r', 'v']).is_some_and(|number| {
        !number.is_empty()
            && number
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'_')
    })
}

/// The name of the property every assignment to the variable reads, when they agree.
fn held_property<'a>(script: &Script<'a>, variable: SymbolId) -> Option<&'a str> {
    let semantic = &script.semantic;
    let AstKind::VariableDeclarator(declarator) = semantic.symbol_declaration(variable).kind()
    else {
        return None;
    };
    let initial = declarator.init.as_ref()?;
    if !initial.is_member_expression() {
        return None;
    }

    // A property read by a computed key gives no name, and leaves it to the later assignments.
    let mut names = BTreeSet::from_iter(property_name(initial));
    for reference in semantic.symbol_references(variable) {
        if reference.is_write() {
            let value = value_assigned_to(script, reference.node_id())?;
            names.insert(property_name(value)?);
        }
    }

    let name = names.pop_first()?;
    names.is_empty().then_some(name)
}

/// `object.name` or `object["name"]` gives `name`.
fn property_name<'a>(expression: &Expression<'a>) -> Option<&'a str> {
    expression
        .as_member_expression()?
        .static_property_name()?
        .as_str()
        .filter(|name| is_identifier(name))
}

fn is_good_name(name: &str) -> bool {
    name.len() >= MIN_LENGTH
        && !is_reserved_word(name)
        && !DELICATE.contains(&name)
        && !UNHELPFUL.contains(&name)
}

/// Whether `inner`, under the same name as `outer`, would be found where `outer` is meant.
fn hides(script: &Script, inner: SymbolId, outer: SymbolId) -> bool {
    let semantic = &script.semantic;
    let inner_scope = semantic.symbol_scope(inner);
    let outer_scope = semantic.symbol_scope(outer);
    if inner_scope == outer_scope {
        return true;
    }

    is_within_scope(script, inner_scope, outer_scope)
        && semantic
            .symbol_references(outer)
            .any(|mention| is_within_scope(script, mention.scope_id(), inner_scope))
}

fn rename(script: &Script, variable: SymbolId, name: &str, edits: &mut Edits) {
    let semantic = &script.semantic;
    if let AstKind::VariableDeclarator(declarator) = semantic.symbol_declaration(variable).kind() {
        edits.replace(declarator.id.span(), name);
    }
    for reference in semantic.symbol_references(variable) {
        edits.replace(semantic.reference_span(reference), name);
    }
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::name_after_property;

    #[test]
    fn names_a_register_after_the_property_it_always_holds() {
        let program =
            "function f(o) { var r7 = o.coreTiming; if (o) r7 = o.coreTiming; return r7 + r7; }";
        let expected = "function f(o) { var coreTiming = o.coreTiming; if (o) coreTiming = o.coreTiming; return coreTiming + coreTiming; }";
        assert_eq!(once(program, name_after_property), expected);
    }

    #[test]
    fn leaves_a_register_whose_assignments_disagree_or_whose_name_is_taken() {
        let disagree = "function f(o) { var r7 = o.host; r7 = o.path; return r7; }";
        assert_eq!(once(disagree, name_after_property), disagree);

        let taken = "function f(o) { var r7 = o.host; var host = 1; return r7 + host; }";
        assert_eq!(once(taken, name_after_property), taken);
    }

    #[test]
    fn does_not_hide_a_variable_an_inner_function_reads() {
        let program = "function f(o) { var v7_1 = o.host; function g(p) { var r8 = p.host; return r8 + v7_1; } }";
        let expected = "function f(o) { var host = o.host; function g(p) { var r8 = p.host; return r8 + host; } }";
        assert_eq!(once(program, name_after_property), expected);
    }

    #[test]
    fn gives_a_name_twice_where_neither_variable_hides_the_other() {
        let program = "function f(o) { var r7 = o.host; function g(p) { var r8 = p.host; return r8; } return r7; }";
        let expected = "function f(o) { var host = o.host; function g(p) { var host = p.host; return host; } return host; }";
        assert_eq!(once(program, name_after_property), expected);
    }
}
