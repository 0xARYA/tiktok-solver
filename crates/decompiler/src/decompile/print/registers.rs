use std::collections::BTreeSet;

use crate::lift::registers::preloaded;

use crate::decompile::graph::cfg::Cfg;
use crate::decompile::graph::webs::COPY_SHIFT;

/// The unboxed registers of a structured function and how each is written.
#[derive(Default)]
pub struct Registers {
    read: BTreeSet<u32>,
    assigned: BTreeSet<u32>,
}

impl Registers {
    pub fn of(cfg: &Cfg) -> Self {
        let mut registers = Self::default();
        for block in cfg.blocks.values() {
            for item in 0..=block.statements.len() {
                registers.read.extend(block.reads(item));
                registers.assigned.extend(block.writes(item));
            }
        }
        registers
    }

    pub fn name(&self, register: u32) -> String {
        match self.fixed_value(register) {
            Some(value) => value.to_string(),
            None => variable(register),
        }
    }

    /// Declarators for every register that needs a variable.
    pub fn declarations(&self) -> Vec<String> {
        self.read
            .union(&self.assigned)
            .filter(|register| self.fixed_value(**register).is_none())
            .map(|register| match preloaded(*register) {
                Some(value) => format!("{} = {value}", variable(*register)),
                None => variable(*register),
            })
            .collect()
    }

    /// What a preloaded register that is never assigned holds throughout.
    fn fixed_value(&self, register: u32) -> Option<&'static str> {
        if self.assigned.contains(&register) {
            return None;
        }
        preloaded(register)
    }
}

/// `r7` for a register, `r7_2` for the second unrelated value kept in it.
fn variable(register: u32) -> String {
    let base = register & ((1 << COPY_SHIFT) - 1);
    match register >> COPY_SHIFT {
        0 => format!("r{base}"),
        copy => format!("r{base}_{}", copy + 1),
    }
}
