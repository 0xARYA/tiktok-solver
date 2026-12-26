//! Turns boxed registers into plain variables.
//!
//! The dispatcher shares a register between a function and the functions it creates by putting
//! it in a box, `{ v: value }`. Bytecode functions copy the box by reference when they start;
//! native handlers reach it by register every time. Nested JavaScript functions share variables
//! anyway, so a box that is only ever read or written through `.v` is just a variable, provided
//! no function can be holding a copy of an earlier box when a new one is made.

mod boxes;
mod initialization;
mod uses;

use std::collections::BTreeMap;

use crate::syntax::{Edits, Script};
use oxc::ast::AstKind;
use oxc::semantic::SymbolId;

use super::remove_variables;
use boxes::Boxes;
use uses::Use;

/// Rewrites every box that qualifies. Boxes that do not are left exactly as they are.
pub fn unbox(script: &Script) -> Edits {
    let boxes = Boxes::find(script);
    let variables = variables(script, &boxes);
    let is_unboxed_copy =
        |symbol: SymbolId| variables.contains_key(&symbol) && boxes.owners[&symbol] != Some(symbol);

    let mut edits = Edits::default();
    for (symbol, variable) in &variables {
        for usage in &boxes.uses[symbol] {
            // A copy needs no variable of its own, so its declaration goes instead.
            if !(matches!(usage, Use::Declaration(_)) && is_unboxed_copy(*symbol)) {
                usage.rewrite(variable, &mut edits);
            }
        }
    }

    for node in script.semantic.nodes().iter() {
        if let AstKind::VariableDeclaration(declaration) = node.kind() {
            remove_variables(&mut edits, declaration, is_unboxed_copy);
        }
    }
    edits
}

/// Each unboxed symbol with the variable that replaces it; copies map to their owner's variable.
fn variables(script: &Script, boxes: &Boxes) -> BTreeMap<SymbolId, String> {
    let mut variables = BTreeMap::new();
    for group in boxes.groups() {
        if let Some(variable) = boxes.variable(script, &group) {
            let members = group.members.into_iter();
            variables.extend(members.map(|member| (member, variable.clone())));
        }
    }
    variables
}

#[cfg(test)]
mod tests {
    use crate::decompile::rewrite::once;

    use super::unbox;

    #[test]
    fn a_box_shared_with_an_inner_function_becomes_a_variable() {
        let program = "function f() { var b9_0, r7; b9_0 = { v: 1 }; function g() { var b3_1; b3_1 = b9_0; return b3_1.v + 1; } b9_0.v = g(); return b9_0.v; }";
        let expected = "function f() { var v9_0, r7; v9_0 = 1; function g() {   return v9_0 + 1; } v9_0 = g(); return v9_0; }";
        assert_eq!(once(program, unbox), expected);
    }

    #[test]
    fn a_copied_box_created_in_a_loop_stays_a_box() {
        let program = "function f() { var b9_0; for (;;) { b9_0 = { v: 1 }; g(); } function g() { var b3_1; b3_1 = b9_0; return b3_1.v; } }";
        assert_eq!(once(program, unbox), program);
    }

    #[test]
    fn a_copied_box_replaced_before_anything_is_called_becomes_a_variable() {
        let program = "function f() { var b9_0 = { v: void 0 }; b9_0 = { v: function() { return 1; } }; function g() { var b3_1; b3_1 = b9_0; return b3_1.v(); } return b9_0 = { v: 1 }, g(); }";
        let expected = "function f() { var v9_0 = void 0; v9_0 = function() { return 1; }; function g() {   return v9_0(); } return v9_0 = 1, g(); }";
        assert_eq!(once(program, unbox), expected);
    }

    #[test]
    fn a_copied_box_replaced_after_a_call_stays_a_box() {
        let program = "function f() { var b9_0 = { v: void 0 }; g(); b9_0 = { v: 2 }; function g() { var b3_1; b3_1 = b9_0; return b3_1.v; } }";
        assert_eq!(once(program, unbox), program);
    }

    #[test]
    fn a_box_passed_around_stays_a_box() {
        let program = "function f() { var b9_0; b9_0 = { v: 1 }; return g(b9_0); }";
        assert_eq!(once(program, unbox), program);
    }

    #[test]
    fn a_box_made_of_a_list_keeps_the_last_value() {
        let program = "function f() { var b9_0; b9_0 = { v: (g(), 1) }; return b9_0.v; }";
        let expected = "function f() { var v9_0; v9_0 = (g(), 1); return v9_0; }";
        assert_eq!(once(program, unbox), expected);
    }

    #[test]
    fn a_box_made_from_another_one_becomes_a_variable_too() {
        let program = "function f() { var b8_0, b9_0; b9_0 = { v: 1 }; b8_0 = { v: b9_0.v + 1 }; return b8_0.v; }";
        let expected = "function f() { var v8_0, v9_0; v9_0 = 1; v8_0 = v9_0 + 1; return v8_0; }";
        assert_eq!(once(program, unbox), expected);
    }
}
