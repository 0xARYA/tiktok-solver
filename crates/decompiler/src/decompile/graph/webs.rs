//! Gives each unrelated value its own register.
//!
//! The compiler reuses a register as soon as its value is dead, so one name stands for many
//! things. Every write that some read can see, together with the other writes that read can
//! see, forms a web; webs of one register that share no read are separate variables.

use std::collections::{BTreeMap, BTreeSet};

use crate::decompile::graph::cfg::{Block, Cfg};
use crate::decompile::graph::tries::Tries;
use crate::decompile::ir::{Expr, Stmt};

/// The split copy `copy` of a register is numbered `register | copy << COPY_SHIFT`.
pub const COPY_SHIFT: u32 = 16;

/// The number of one write of a register, or of the value the register holds on entry.
type Definition = usize;
/// The definitions of each register that can be the one in force.
type Reaching = BTreeMap<u32, BTreeSet<Definition>>;

pub fn split_registers(cfg: &mut Cfg, tries: &Tries) {
    let mut webs = Webs::of(cfg);
    let mut reaching = webs.solve(cfg, tries);

    let copies = webs.copies();
    for (address, block) in &mut cfg.blocks {
        let state = reaching.remove(address).unwrap_or_default();
        webs.rename(*address, block, state, &copies);
    }
}

#[derive(Default)]
struct Webs {
    /// The register of each definition.
    registers: Vec<u32>,
    /// The definition standing for each register's value on entry.
    on_entry: BTreeMap<u32, Definition>,
    /// Registers whose entry value some read can see.
    read_on_entry: BTreeSet<u32>,
    /// The definition made by each item of each block, per register.
    made: BTreeMap<(u32, usize, u32), Definition>,
    /// Union-find parents over definitions.
    parents: Vec<Definition>,
}

impl Webs {
    /// Every definition as a web of its own.
    fn of(cfg: &Cfg) -> Self {
        let mut webs = Self::default();

        let mut named = BTreeSet::new();
        for block in cfg.blocks.values() {
            for item in 0..=block.statements.len() {
                named.extend(block.reads(item));
                named.extend(block.writes(item));
            }
        }
        for register in named {
            let definition = webs.define(register);
            webs.on_entry.insert(register, definition);
        }

        for (address, block) in &cfg.blocks {
            for item in 0..=block.statements.len() {
                for register in block.writes(item) {
                    let definition = webs.define(register);
                    webs.made.insert((*address, item, register), definition);
                }
            }
        }
        webs
    }

    fn define(&mut self, register: u32) -> Definition {
        let definition = self.registers.len();
        self.registers.push(register);
        self.parents.push(definition);
        definition
    }

    /// The definition that stands for the web this one belongs to.
    fn find(&self, mut definition: Definition) -> Definition {
        while self.parents[definition] != definition {
            definition = self.parents[definition];
        }
        definition
    }

    fn union(&mut self, definitions: &BTreeSet<Definition>) {
        let Some(first) = definitions.first() else {
            return;
        };

        let web = self.find(*first);
        for definition in definitions {
            let joined = self.find(*definition);
            self.parents[joined] = web;
        }
    }

    /// Finds what reaches the start of every block, joining definitions that share a read.
    fn solve(&mut self, cfg: &Cfg, tries: &Tries) -> BTreeMap<u32, Reaching> {
        let on_entry: Reaching = self
            .on_entry
            .iter()
            .map(|(register, definition)| (*register, BTreeSet::from([*definition])))
            .collect();
        let mut reaching = BTreeMap::from([(cfg.entry, on_entry)]);

        let mut changed = true;
        while changed {
            changed = false;
            for (address, block) in &cfg.blocks {
                let Some(start) = reaching.get(address).cloned() else {
                    continue;
                };
                let (end, anywhere) = self.run(*address, block, start);

                for successor in block.terminator.successors() {
                    changed |= merge(reaching.entry(successor).or_default(), &end);
                }
                // An exception leaves with whatever was in force at that moment.
                for handler in tries.abandoned_to(*address) {
                    changed |= merge(reaching.entry(handler).or_default(), &anywhere);
                }
            }
        }
        reaching
    }

    /// Runs a block: what is in force at its end, and what was in force at any point in it.
    fn run(&mut self, address: u32, block: &Block, mut state: Reaching) -> (Reaching, Reaching) {
        let mut anywhere = state.clone();
        for item in 0..=block.statements.len() {
            for register in block.reads(item) {
                let Some(seen) = state.get(&register) else {
                    continue;
                };
                if seen.contains(&self.on_entry[&register]) {
                    self.read_on_entry.insert(register);
                }
                self.union(seen);
            }

            // `r++` reads the value it replaces, so the two are one variable.
            let updated = block.updates(item);
            for register in block.writes(item) {
                let definition = self.made[&(address, item, register)];
                let replaced = state.insert(register, BTreeSet::from([definition]));
                if updated.contains(&register) {
                    let mut joined = replaced.unwrap_or_default();
                    joined.insert(definition);
                    self.union(&joined);
                }
            }
            merge(&mut anywhere, &state);
        }
        (state, anywhere)
    }

    /// The copy number of each web. The web a register's entry value belongs to comes first
    /// when anything reads that value; the rest follow in the order they are first written.
    fn copies(&self) -> BTreeMap<Definition, u32> {
        let mut webs_of: BTreeMap<u32, Vec<Definition>> = BTreeMap::new();
        for (definition, register) in self.registers.iter().enumerate() {
            let is_unread_entry =
                self.on_entry[register] == definition && !self.read_on_entry.contains(register);
            if is_unread_entry {
                continue;
            }

            let web = self.find(definition);
            let webs = webs_of.entry(*register).or_default();
            if !webs.contains(&web) {
                webs.push(web);
            }
        }

        let numbered = webs_of.values().flat_map(|webs| webs.iter().zip(0..));
        numbered.map(|(web, copy)| (*web, copy)).collect()
    }

    /// Renames the registers of a block entered with `state` in force.
    fn rename(
        &self,
        address: u32,
        block: &mut Block,
        mut state: Reaching,
        copies: &BTreeMap<Definition, u32>,
    ) {
        for item in 0..=block.statements.len() {
            let written = block.writes(item);

            for expression in block.expressions_mut(item) {
                rename_reads(expression, &|register| {
                    self.renamed(register, &state, copies)
                });
            }

            for register in written {
                let definition = self.made[&(address, item, register)];
                state.insert(register, BTreeSet::from([definition]));
            }
            if let Some(Stmt::Assign { register, .. }) = block.statements.get_mut(item) {
                *register = self.renamed(*register, &state, copies);
            }
        }
    }

    /// The register's number once split, where `state` is in force.
    fn renamed(&self, register: u32, state: &Reaching, copies: &BTreeMap<Definition, u32>) -> u32 {
        let in_force = state.get(&register).and_then(BTreeSet::first);
        let definition = in_force.unwrap_or(&self.on_entry[&register]);
        let copy = copies.get(&self.find(*definition)).unwrap_or(&0);
        register | copy << COPY_SHIFT
    }
}

/// Adds what `from` has to `into`. Returns whether anything was new.
fn merge(into: &mut Reaching, from: &Reaching) -> bool {
    let mut changed = false;
    for (register, definitions) in from {
        let known = into.entry(*register).or_default();
        let before = known.len();
        known.extend(definitions);
        changed |= known.len() != before;
    }
    changed
}

fn rename_reads(expression: &mut Expr, renamed: &impl Fn(u32) -> u32) {
    if let Expr::Register(register) = expression {
        *register = renamed(*register);
    }
    for child in expression.children_mut() {
        rename_reads(child, renamed);
    }
}
