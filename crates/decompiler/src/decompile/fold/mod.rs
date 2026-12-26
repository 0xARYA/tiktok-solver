//! Folds temporaries away: `r11 = "userAgent"; r7 = r9[r11]` becomes `r7 = r9.userAgent`.

mod constants;
mod literals;
mod methods;
mod place;
mod reads;

use std::collections::BTreeSet;

use crate::decompile::graph::cfg::{Block, Cfg};
use crate::decompile::graph::liveness::liveness;
use crate::decompile::graph::tries::Tries;
use crate::decompile::ir::{Expr, Stmt};

use constants::inline_function_constants;
use literals::absorb_next;
use methods::as_method_calls;
use reads::*;

pub use literals::absorb_addition;
pub use place::place_first;

pub fn fold(cfg: &mut Cfg, tries: &Tries) {
    let updated = updated_in_place(cfg);
    let repeated_closures = cfg.closures_made_in_cycles(tries);
    inline_function_constants(cfg, &updated, &repeated_closures);

    let mut changed = true;
    while changed {
        changed = false;
        let live = liveness(cfg, tries);

        for (address, block) in &mut cfg.blocks {
            // What a handler reads must hold the value the bytecode gave it whenever an exception can occur.
            let mut pinned = updated.clone();
            for handler in tries.abandoned_to(*address) {
                pinned.extend(live.before.get(&handler).into_iter().flatten());
            }

            let folder = Folder {
                live_out: &live.after[address],
                pinned: &pinned,
            };
            while folder.fold_once(block) || as_method_calls(block) {
                changed = true;
            }
        }
    }
}

/// Registers changed by `r++` or `r--`. Their reads and writes are left exactly where they are.
fn updated_in_place(cfg: &Cfg) -> BTreeSet<u32> {
    cfg.blocks
        .values()
        .flat_map(|block| &block.statements)
        .flat_map(Stmt::updated)
        .collect()
}

struct Folder<'a> {
    /// Registers read once the block has ended.
    live_out: &'a BTreeSet<u32>,
    /// Registers whose assignments stay as they are.
    pinned: &'a BTreeSet<u32>,
}

impl Folder<'_> {
    /// Folds the first assignment that can be folded. Returns whether one was.
    fn fold_once(&self, block: &mut Block) -> bool {
        (0..block.statements.len()).any(|index| self.fold_assignment(block, index))
    }

    fn fold_assignment(&self, block: &mut Block, index: usize) -> bool {
        let Stmt::Assign { register, value } = block.statements[index].clone() else {
            return false;
        };
        if self.pinned.contains(&register) {
            return false;
        }
        if absorb_next(block, index) {
            return true;
        }

        // A fold may remove the statement, so the dead check only follows one that did nothing.
        self.fold_value(block, index, register, &value)
            || self.drop_if_dead(block, index, register, &value)
    }

    /// Puts an assigned value where its register is read, in the way that is safe for such a value.
    fn fold_value(&self, block: &mut Block, index: usize, register: u32, value: &Expr) -> bool {
        let updated = block.updates(index);
        if !updated.is_empty() {
            // `r7 = r13++` moves into the next statement like any other value, provided that statement
            // has nothing else to do with r13: a read there would see it before or after the update.
            let next_reads = block.reads(index + 1);
            return !next_reads.iter().any(|read| updated.contains(read))
                && self.move_into_next(block, index, register, value);
        }

        match value {
            // A block ends where a `try` begins, so no other `catch` runs before the block's reads.
            Expr::Literal(_) | Expr::Caught => {
                substitute_until_redefined(block, index, register, value, None)
            }
            Expr::Register(source) if *source == register => false,
            Expr::Register(source) => {
                substitute_until_redefined(block, index, register, value, Some(*source))
            }
            fresh if fresh.is_fresh() => self.move_to_only_read(block, index, register, fresh),
            _ => self.move_into_next(block, index, register, value),
        }
    }

    /// Moves a computed value into the next statement when that is its only reader
    /// and nothing with an effect would be evaluated before it there.
    fn move_into_next(&self, block: &mut Block, index: usize, register: u32, value: &Expr) -> bool {
        let is_placed = self.is_only_read_in(block, index + 1, register)
            && place_first(block.expressions_mut(index + 1), register, value);
        if is_placed {
            block.statements.remove(index);
        }
        is_placed
    }

    /// A fresh value moves to the one later statement that reads it, however far down the block,
    /// as long as the registers it is made of still hold the same values there.
    fn move_to_only_read(
        &self,
        block: &mut Block,
        index: usize,
        register: u32,
        value: &Expr,
    ) -> bool {
        let mut later = index + 1..=block.statements.len();
        let Some(reader) = later.find(|item| count_reads(block, *item, register) > 0) else {
            return false;
        };
        if !self.is_only_read_in(block, reader, register) {
            return false;
        }

        let mut made_of = Vec::new();
        value.registers(&mut made_of);
        // A write to the register itself ends this value: what reads it later reads the new one.
        let is_ended = (index + 1..reader)
            .flat_map(|item| block.writes(item))
            .any(|written| written == register || made_of.contains(&written));
        let updated_there = block.updates(reader);
        if is_ended || made_of.iter().any(|part| updated_there.contains(part)) {
            return false;
        }

        let is_replaced = block
            .expressions_mut(reader)
            .into_iter()
            .any(|expression| replace_reads(expression, register, value));
        if is_replaced {
            block.statements.remove(index);
        }
        is_replaced
    }

    /// An assignment nothing reads goes away; if computing its value has an effect, the computation stays.
    fn drop_if_dead(&self, block: &mut Block, index: usize, register: u32, value: &Expr) -> bool {
        let is_noop = *value == Expr::Register(register);
        if !is_noop && self.is_read_after(block, index, register) {
            return false;
        }

        if value.is_effect_free() {
            block.statements.remove(index);
        } else {
            block.statements[index] = Stmt::Evaluate(value.clone());
        }
        true
    }

    /// Whether the item reads the register once, and nothing reads that value of it afterwards.
    fn is_only_read_in(&self, block: &Block, item: usize, register: u32) -> bool {
        count_reads(block, item, register) == 1
            && (block.defines(item) == Some(register) || !self.is_read_after(block, item, register))
    }

    /// Whether the value the register has after the item can still be read, in the block or once it ends.
    fn is_read_after(&self, block: &Block, item: usize, register: u32) -> bool {
        for later in item + 1..=block.statements.len() {
            if count_reads(block, later, register) > 0 {
                return true;
            }
            if block.defines(later) == Some(register) {
                return false;
            }
        }
        self.live_out.contains(&register)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::Folder;
    use crate::decompile::graph::cfg::Block;
    use crate::decompile::ir::{Expr, Stmt, Terminator};

    fn fold(statements: Vec<Stmt>) -> Vec<Stmt> {
        fold_before(Expr::undefined(), statements)
    }

    fn fold_before(returned: Expr, statements: Vec<Stmt>) -> Vec<Stmt> {
        let mut block = Block {
            statements,
            terminator: Terminator::Return(returned),
        };
        let folder = Folder {
            live_out: &BTreeSet::new(),
            pinned: &BTreeSet::new(),
        };
        while folder.fold_once(&mut block) {}

        block.statements
    }

    fn assign(register: u32, value: Expr) -> Stmt {
        Stmt::Assign { register, value }
    }

    fn call(callee: Expr) -> Stmt {
        Stmt::Evaluate(Expr::Call {
            callee: Box::new(callee),
            receiver: Box::new(Expr::Opaque("v33_1".into())),
            arguments: Vec::new(),
        })
    }

    #[test]
    fn a_fresh_value_moves_to_its_only_reader_further_down() {
        let closure = Expr::Closure(0x3c67);
        let other = assign(9, Expr::Opaque("v1_1".into()));
        let statements = vec![assign(7, closure.clone()), other, call(Expr::Register(7))];

        assert_eq!(fold(statements), [call(closure)]);
    }

    #[test]
    fn a_fresh_value_does_not_move_past_a_new_value_for_its_register() {
        let send = Expr::Member(
            Box::new(Expr::Opaque("v33_1".into())),
            Box::new(Expr::Literal("\"send\"".into())),
        );
        let statements = vec![
            assign(7, Expr::Closure(0x3c67)),
            assign(7, send.clone()),
            call(Expr::Register(7)),
        ];

        assert_eq!(fold(statements), [call(send)]);
    }

    /// `r16 = parseInt(r14); r11.push(r16);`
    #[test]
    fn a_call_does_not_move_into_the_arguments_of_a_method_looked_up_after_it() {
        let parsed = Expr::Call {
            callee: Box::new(Expr::Global("parseInt".into())),
            receiver: Box::new(Expr::undefined()),
            arguments: vec![Expr::Register(14)],
        };
        let push = Expr::Method {
            object: Box::new(Expr::Register(11)),
            key: Box::new(Expr::Literal("\"push\"".into())),
            arguments: vec![Expr::Register(16)],
        };
        let statements = vec![assign(16, parsed), Stmt::Evaluate(push)];

        assert_eq!(fold(statements.clone()), statements);
    }

    /// `r7 = r13; return r13++ < r7;`
    #[test]
    fn a_copy_is_not_read_after_its_source_changes_in_the_terminator() {
        let copy = assign(7, Expr::Register(13));
        let update = Expr::PostUpdate("++", Box::new(Expr::Register(13)));
        let compared = Expr::Binary("<", Box::new(update), Box::new(Expr::Register(7)));

        assert_eq!(fold_before(compared, vec![copy.clone()]), [copy]);
    }
}
