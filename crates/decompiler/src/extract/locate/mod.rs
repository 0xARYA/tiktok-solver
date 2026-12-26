//! Finds the virtual machine inside a bundle by the shape of its code, not by its names.

mod dispatcher;
mod frame;
pub mod helpers;
mod role;
mod siblings;
mod state;

use std::collections::HashMap;

use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::{NodeId, SymbolId};

use crate::error::{Error, Result};
use crate::syntax::Script;

use dispatcher::Dispatcher;
use frame::FrameObject;
use siblings::Siblings;

pub use role::Role;

/// Shorter arrays are not the handler table.
const SMALLEST_HANDLER_TABLE: usize = 21;

/// Where each part of the virtual machine sits in the script.
pub struct Layout<'a> {
    pub dispatcher: Dispatcher<'a>,
    pub dispatcher_symbol: SymbolId,
    pub roles: HashMap<SymbolId, Role>,
    /// Outer variables only the handlers use, with the name handler source gives each.
    pub state: HashMap<SymbolId, String>,
    pub handlers: &'a ArrayExpression<'a>,
    pub bytecode: &'a Expression<'a>,
    pub strings: &'a ArrayExpression<'a>,
    pub numbers: Option<&'a ArrayExpression<'a>>,
}

pub fn layout<'a>(script: &Script<'a>) -> Result<Layout<'a>> {
    let (function, closure) = find_dispatcher(script)?;
    let dispatcher = Dispatcher::of(function)?;
    let siblings = Siblings::of(script, closure);

    let dispatcher_symbol = siblings
        .functions
        .iter()
        .find(|(_, sibling)| sibling.span == function.span)
        .map(|(symbol, _)| *symbol)
        .ok_or(Error::NotFound("dispatcher binding"))?;
    let handlers = handler_table(script, &siblings, dispatcher.handlers_name)?;
    let (strings_symbol, strings) = siblings
        .largest_array(is_string_entry)
        .ok_or(Error::NotFound("string pool"))?;
    let numbers = siblings.largest_array(is_number_entry);

    let global = global_symbol(script, handlers).ok_or(Error::NotFound("global object"))?;
    let halt = siblings
        .symbol(dispatcher.halt_name)
        .ok_or(Error::NotFound("halt sentinel binding"))?;

    let mut roles = HashMap::from([
        (dispatcher_symbol, Role::Enter),
        (halt, Role::Halt),
        (global, Role::Global),
        (strings_symbol, Role::Strings),
    ]);
    roles.extend(numbers.map(|(symbol, _)| (symbol, Role::Numbers)));
    roles.extend(helper_roles(script, &siblings, &dispatcher));
    roles.extend(decrypt_roles(script, &siblings)?);

    Ok(Layout {
        bytecode: siblings
            .value(dispatcher.bytecode_name)
            .ok_or(Error::NotFound("bytecode initializer"))?,
        dispatcher,
        dispatcher_symbol,
        state: state::of(script, handlers, &roles),
        roles,
        handlers,
        strings,
        numbers: numbers.map(|(_, array)| array),
    })
}

/// The dispatcher function and the closure it is declared in.
fn find_dispatcher<'a>(script: &Script<'a>) -> Result<(&'a Function<'a>, &'a Function<'a>)> {
    let nodes = script.semantic.nodes();

    let (node, dispatcher) = nodes
        .iter()
        .find_map(|node| match node.kind() {
            AstKind::Function(function) if FrameObject::of(function).is_some() => {
                Some((node.id(), function))
            }
            _ => None,
        })
        .ok_or(Error::NotFound("dispatcher"))?;
    let closure = nodes
        .ancestor_kinds(node)
        .find_map(|kind| match kind {
            AstKind::Function(closure) => Some(closure),
            _ => None,
        })
        .ok_or(Error::NotFound("dispatcher closure"))?;

    Ok((dispatcher, closure))
}

/// The handler table is either the variable's initializer or assigned to it once.
fn handler_table<'a>(
    script: &Script<'a>,
    siblings: &Siblings<'a>,
    name: &str,
) -> Result<&'a ArrayExpression<'a>> {
    let symbol = siblings
        .symbol(name)
        .ok_or(Error::NotFound("handler table binding"))?;
    let is_table = |array: &ArrayExpression| array.elements.len() >= SMALLEST_HANDLER_TABLE;

    if let Some(Expression::ArrayExpression(array)) = siblings.value(name)
        && is_table(array)
    {
        return Ok(array);
    }

    let assigned = script.semantic.nodes().iter().find_map(|node| {
        let AstKind::AssignmentExpression(assignment) = node.kind() else {
            return None;
        };
        let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left else {
            return None;
        };
        let Expression::ArrayExpression(array) = &assignment.right else {
            return None;
        };

        (script.symbol(target) == Some(symbol) && is_table(array)).then_some(&**array)
    });
    assigned.ok_or(Error::NotFound("handler table"))
}

fn is_string_entry(element: &ArrayExpressionElement) -> bool {
    matches!(
        element,
        ArrayExpressionElement::StringLiteral(_) | ArrayExpressionElement::Identifier(_)
    )
}

fn is_number_entry(element: &ArrayExpressionElement) -> bool {
    matches!(
        element,
        ArrayExpressionElement::NumericLiteral(_) | ArrayExpressionElement::UnaryExpression(_)
    )
}

/// `if (!(name in global)) throw ...` inside a handler names the global object.
fn global_symbol(script: &Script, handlers: &ArrayExpression) -> Option<SymbolId> {
    script.semantic.nodes().iter().find_map(|node| {
        let AstKind::BinaryExpression(binary) = node.kind() else {
            return None;
        };
        let Expression::Identifier(global) = &binary.right else {
            return None;
        };

        let is_guard = binary.operator == BinaryOperator::In
            && handlers.span.contains_inclusive(binary.span)
            && throws_unless(script, node.id());
        is_guard.then(|| script.symbol(global)).flatten()
    })
}

/// `if (!(condition)) throw ...`
fn throws_unless(script: &Script, condition: NodeId) -> bool {
    let mut ancestors = script
        .semantic
        .nodes()
        .ancestor_kinds(condition)
        .filter(|kind| !matches!(kind, AstKind::SequenceExpression(_)));

    let is_negated = matches!(ancestors.next(), Some(AstKind::UnaryExpression(_)));
    let guards_throw = match ancestors.next() {
        Some(AstKind::IfStatement(guard)) => {
            matches!(guard.consequent, Statement::ThrowStatement(_))
        }
        _ => false,
    };

    is_negated && guards_throw
}

/// The helpers that work on the frame and the `typeof` helper.
fn helper_roles(
    script: &Script,
    siblings: &Siblings,
    dispatcher: &Dispatcher,
) -> Vec<(SymbolId, Role)> {
    let frame_helpers = siblings.functions.iter().filter_map(|(symbol, function)| {
        Some((*symbol, helpers::classify(script, function, dispatcher)?))
    });
    let type_of = type_of_helper(script).map(|symbol| (symbol, Role::TypeOf));

    frame_helpers.chain(type_of).collect()
}

/// The transpiler's `typeof` helper: one parameter, and a test of `typeof Symbol.iterator`.
fn type_of_helper(script: &Script) -> Option<SymbolId> {
    script.semantic.nodes().iter().find_map(|node| {
        let AstKind::Function(function) = node.kind() else {
            return None;
        };

        let text = script.text(function.span);
        let is_helper = function.params.items.len() == 1 && text.contains("typeof Symbol.iterator");
        is_helper
            .then(|| function.id.as_ref()?.symbol_id.get())
            .flatten()
    })
}

/// The string decrypt function and the cache it fills.
fn decrypt_roles(script: &Script, siblings: &Siblings) -> Result<[(SymbolId, Role); 2]> {
    let decrypt =
        decrypt_function(script, siblings).ok_or(Error::NotFound("string decrypt function"))?;
    let cache = cache_symbol(script, decrypt).ok_or(Error::NotFound("string cache"))?;

    Ok([(decrypt, Role::Decrypt), (cache, Role::Cache)])
}

/// Two parameters, XOR of character codes against a cycling key.
fn decrypt_function(script: &Script, siblings: &Siblings) -> Option<SymbolId> {
    let decrypts = |function: &Function| {
        let text = script.text(function.span);
        function.params.items.len() == 2
            && text.contains("fromCharCode")
            && text.contains("charCodeAt")
            && text.contains('^')
    };

    siblings
        .functions
        .iter()
        .find(|(_, function)| decrypts(function))
        .map(|(symbol, _)| *symbol)
}

/// `cache[key] = decrypt(...)` names the cache.
fn cache_symbol(script: &Script, decrypt: SymbolId) -> Option<SymbolId> {
    script.semantic.nodes().iter().find_map(|node| {
        let AstKind::AssignmentExpression(assignment) = node.kind() else {
            return None;
        };
        let AssignmentTarget::ComputedMemberExpression(target) = &assignment.left else {
            return None;
        };
        let Expression::CallExpression(call) = &assignment.right else {
            return None;
        };
        let (Expression::Identifier(cache), Expression::Identifier(callee)) =
            (&target.object, &call.callee)
        else {
            return None;
        };

        (script.symbol(callee) == Some(decrypt))
            .then(|| script.symbol(cache))
            .flatten()
    })
}
