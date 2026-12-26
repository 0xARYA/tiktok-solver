//! Object and array literals the bytecode builds one property or element at a time.

use crate::decompile::graph::cfg::Block;
use crate::decompile::ir::{Expr, Stmt};
use crate::decompile::runtime::DEFINE;

/// Takes the statement that next reads a literal into the literal, when it adds to it.
///
/// When other statements come between the two, the literal first moves down to the addition,
/// which changes nothing as long as it is a fresh value those statements leave alone.
pub(super) fn absorb_next(block: &mut Block, index: usize) -> bool {
    let Some(reader) = next_reader(block, index) else {
        return false;
    };

    let (before, after) = block.statements.split_at_mut(reader);
    let is_absorbed = absorb_addition(&mut before[index], &after[0]);
    if is_absorbed {
        block.statements.remove(reader);
        block.statements[index..reader].rotate_left(1);
    }
    is_absorbed
}

/// The first later statement that reads the literal: the next one, or one further down that
/// the literal can move to because nothing in between touches it or what it is made of.
fn next_reader(block: &Block, index: usize) -> Option<usize> {
    let Stmt::Assign { register, value } = &block.statements[index] else {
        return None;
    };
    let mut later = index + 1..block.statements.len();
    let reader = later.find(|item| block.reads(*item).contains(register))?;

    let is_adjacent = reader == index + 1;
    let is_touched = |written: u32| written == *register || value.reads(written);
    let can_move = value.is_fresh()
        && !(index + 1..reader)
            .flat_map(|item| block.writes(item))
            .any(is_touched);
    (is_adjacent || can_move).then_some(reader)
}

/// Takes `next` into the literal `statement` assigns, when `next` adds a property or an element to it:
/// `r = {}; define(r, k, v);` is `r = { k: v };` and `r = []; r.push(x);` is `r = [x];`.
/// Nothing it adds may read the literal itself.
pub fn absorb_addition(statement: &mut Stmt, next: &Stmt) -> bool {
    let (Stmt::Assign { register, value }, Stmt::Evaluate(next)) = (statement, next) else {
        return false;
    };
    let is_literal = |target: &Expr| *target == Expr::Register(*register);

    match (value, next) {
        (Expr::Object(properties), Expr::Helper(DEFINE, arguments)) => {
            let [target, key, value] = arguments.as_slice() else {
                return false;
            };
            if !is_literal(target) || key.reads(*register) || value.reads(*register) {
                return false;
            }
            properties.push((key.clone(), value.clone()));
        }

        (Expr::Array(elements), Expr::Append(target, element)) => {
            if !is_literal(target) || element.reads(*register) {
                return false;
            }
            elements.push(element.as_ref().clone());
        }

        _ => return false,
    }
    true
}
