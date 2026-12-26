//! Uses a function directly where native code wraps it in a forwarder of the same shape.
//!
//! `function (a, b) { return fn_x.apply(this, arguments); }` behaves as `fn_x` does. It is a
//! different object, with its own parameter count, so it is replaced only where the forwarder
//! is made at most once per call, by the function `fn_x` is declared in, and `fn_x` takes no
//! more parameters than it. Where `fn_x` takes fewer, it gets unused ones to make up the count.

use std::collections::BTreeMap;

use crate::syntax::{Edits, Script};
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, SymbolId};
use oxc::span::Span;

pub fn use_functions_directly(script: &Script) -> Edits {
    let mut forwarders: BTreeMap<SymbolId, Vec<Forwarder>> = BTreeMap::new();
    for node in script.semantic.nodes().iter() {
        if let AstKind::Function(function) = node.kind()
            && let Some((target, forwarder)) = forwarded(script, function, node.id())
        {
            forwarders.entry(target).or_default().push(forwarder);
        }
    }

    let mut edits = Edits::default();
    for (target, forwarders) in forwarders {
        // Two forwarders are two objects; one name would make them the same.
        let [forwarder] = forwarders.as_slice() else {
            continue;
        };
        edits.replace(
            forwarder.span,
            script.semantic.scoping().symbol_name(target),
        );
        if let Some((parameters, text)) = &forwarder.widened {
            edits.replace(*parameters, text);
        }
    }
    edits
}

struct Forwarder {
    span: Span,
    /// The target's parameter list with unused names added, when the forwarder declares more
    /// parameters than the target and so has a greater `length`.
    widened: Option<(Span, String)>,
}

/// The function a forwarder stands for, when it can be used in the forwarder's place.
fn forwarded(script: &Script, forwarder: &Function, node: NodeId) -> Option<(SymbolId, Forwarder)> {
    let target = forwards_to(script, forwarder)?;
    let AstKind::Function(declared) = script.semantic.symbol_declaration(target).kind() else {
        return None;
    };

    let count = declared.params.items.len();
    let wanted = forwarder.params.items.len();
    let is_replaceable = forwarder.is_expression()
        && forwarder.id.is_none()
        && count <= wanted
        && is_made_once(script, node, target);

    is_replaceable.then(|| {
        let widened = (count < wanted).then(|| {
            let text = with_unused_parameters(script, &declared.params, wanted);
            (declared.params.span, text)
        });
        let span = forwarder.span;
        (target, Forwarder { span, widened })
    })
}

/// `{ return target.apply(this, arguments); }` gives the target.
fn forwards_to(script: &Script, function: &Function) -> Option<SymbolId> {
    let [Statement::ReturnStatement(result)] = function.body.as_ref()?.statements.as_slice() else {
        return None;
    };
    let Some(Expression::CallExpression(call)) = &result.argument else {
        return None;
    };
    let Expression::StaticMemberExpression(apply) = &call.callee else {
        return None;
    };
    let Expression::Identifier(target) = &apply.object else {
        return None;
    };
    let [Argument::ThisExpression(_), Argument::Identifier(arguments)] = call.arguments.as_slice()
    else {
        return None;
    };

    let forwards = apply.property.name == "apply" && arguments.name == "arguments";
    script.symbol(target).filter(|_| forwards)
}

/// Whether the function that declares `target` makes the node itself, and not in a loop.
fn is_made_once(script: &Script, node: NodeId, target: SymbolId) -> bool {
    let semantic = &script.semantic;
    let enclosing = semantic.nodes().ancestor_kinds(node).find(|kind| {
        kind.is_iteration_statement()
            || matches!(
                kind,
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_)
            )
    });
    matches!(
        enclosing,
        Some(AstKind::Function(function))
            if function.scope_id.get() == Some(semantic.symbol_scope(target))
    )
}

/// Parameters nothing names change only how many the function says it takes.
fn with_unused_parameters(script: &Script, own: &FormalParameters, count: usize) -> String {
    let named = own
        .items
        .iter()
        .map(|parameter| script.text(parameter.span).to_string());
    let unused = (own.items.len()..count).map(|position| format!("_unused{position}"));
    let all: Vec<String> = named.chain(unused).collect();
    format!("({})", all.join(", "))
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::use_functions_directly;

    #[test]
    fn replaces_a_forwarder_and_gives_the_target_its_parameters() {
        let program = "function f() { function g(a) {} var x = function(n, t, r) { return g.apply(this, arguments); }; }";
        assert_eq!(
            once(program, use_functions_directly),
            "function f() { function g(a, _unused1, _unused2) {} var x = g; }"
        );
    }

    #[test]
    fn keeps_a_forwarder_with_fewer_parameters_or_made_in_a_loop() {
        let program = "function f() { function g(a, b) {} function h() {} var x = function(n) { return g.apply(this, arguments); }; for (;;) y = function() { return h.apply(this, arguments); }; }";
        assert_eq!(once(program, use_functions_directly), program);
    }
}
