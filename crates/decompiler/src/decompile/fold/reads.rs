//! Reads of a register within a block, item by item as [`Block`] numbers them.

use crate::decompile::graph::cfg::Block;
use crate::decompile::ir::Expr;

/// Replaces reads of `register` by `value` in the statements after `index`, up to the next
/// change of `register` or of the register `value` copies. Returns whether any read was replaced.
pub(super) fn substitute_until_redefined(
    block: &mut Block,
    index: usize,
    register: u32,
    value: &Expr,
    source: Option<u32>,
) -> bool {
    let ends_value = |written: u32| written == register || Some(written) == source;

    let mut replaced = false;
    for item in index + 1..=block.statements.len() {
        // `r++` changes a register mid-statement, so a copy made before it is no longer the same value.
        if block.updates(item).into_iter().any(ends_value) {
            break;
        }
        for expression in block.expressions_mut(item) {
            replaced |= replace_reads(expression, register, value);
        }
        if block.defines(item).is_some_and(ends_value) {
            break;
        }
    }
    replaced
}

pub(super) fn count_reads(block: &Block, item: usize, register: u32) -> usize {
    block
        .reads(item)
        .into_iter()
        .filter(|read| *read == register)
        .count()
}

/// Returns whether any read was replaced. `r++` cannot be: it needs the register itself.
pub(super) fn replace_reads(expression: &mut Expr, register: u32, value: &Expr) -> bool {
    if *expression == Expr::Register(register) {
        *expression = value.clone();
        return true;
    }
    if matches!(expression, Expr::PostUpdate(..)) {
        return false;
    }

    let mut replaced = false;
    for child in expression.children_mut() {
        replaced |= replace_reads(child, register, value);
    }
    replaced
}
