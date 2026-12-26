use std::collections::BTreeSet;

use super::reads::replace_reads;
use crate::decompile::graph::cfg::Cfg;
use crate::decompile::ir::{Expr, Stmt};

/// A register set once, to a constant, at the top of the function is a named constant;
/// every read of it becomes the constant.
pub(super) fn inline_function_constants(
    cfg: &mut Cfg,
    pinned: &BTreeSet<u32>,
    repeated_closures: &BTreeSet<u32>,
) {
    for (register, value) in function_constants(cfg, pinned, repeated_closures) {
        for block in cfg.blocks.values_mut() {
            block
                .statements
                .retain(|statement| statement.defined() != Some(register));

            for item in 0..=block.statements.len() {
                for expression in block.expressions_mut(item) {
                    replace_reads(expression, register, &value);
                }
            }
        }
    }
}

/// The constants the entry block assigns to a register nothing else assigns or has read yet.
/// A constant is a literal, or a function the block makes once: every read then names the same one.
fn function_constants(
    cfg: &Cfg,
    pinned: &BTreeSet<u32>,
    repeated_closures: &BTreeSet<u32>,
) -> Vec<(u32, Expr)> {
    let is_constant = |value: &Expr| match value {
        Expr::Literal(_) => true,
        Expr::Closure(entry) => !repeated_closures.contains(entry),
        _ => false,
    };

    let assigned: Vec<u32> = cfg
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter_map(Stmt::defined)
        .collect();
    let is_assigned_once = |register: u32| {
        let assignments = assigned.iter().filter(|assigned| **assigned == register);
        assignments.count() == 1
    };

    let mut read_so_far = BTreeSet::new();
    let mut constants = Vec::new();
    for statement in &cfg.blocks[&cfg.entry].statements {
        read_so_far.extend(statement.used());

        if let Stmt::Assign { register, value } = statement
            && is_constant(value)
            && is_assigned_once(*register)
            && !pinned.contains(register)
            && !read_so_far.contains(register)
        {
            constants.push((*register, value.clone()));
        }
    }
    constants
}
