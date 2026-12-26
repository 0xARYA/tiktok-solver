use std::collections::{BTreeMap, BTreeSet};

use crate::disassemble::Disassembly;
use crate::error::{Error, Result};
use crate::lift::Machine;

/// One function of the program: its code and its place in the closure tree.
#[derive(Debug)]
pub struct Function {
    pub entry: u32,
    /// Registers from this index up hold boxes shared with inner functions.
    pub boundary: u32,
    /// Position among all functions in address order; makes names unique.
    pub index: usize,
    /// The function whose activation creates this one.
    pub parent: Option<u32>,
    pub children: Vec<u32>,
    /// Addresses of the instructions this function can reach, in order.
    pub instructions: Vec<u32>,
}

pub struct Functions {
    by_entry: BTreeMap<u32, Function>,
    pub root: u32,
}

impl Functions {
    pub fn build(machine: &Machine, disassembly: &Disassembly) -> Result<Self> {
        let mut by_entry = BTreeMap::new();
        let mut owned = BTreeSet::new();
        for (index, (&entry, &boundary)) in disassembly.functions.iter().enumerate() {
            let instructions = reachable(machine, disassembly, entry);
            for address in &instructions {
                if !owned.insert(*address) {
                    return Err(Error::SharedInstruction(*address));
                }
            }

            let function = Function {
                entry,
                boundary,
                index,
                parent: None,
                children: Vec::new(),
                instructions,
            };
            by_entry.insert(entry, function);
        }

        let mut functions = Self {
            by_entry,
            root: machine.image.start.ip,
        };
        functions.link(machine, disassembly)?;
        Ok(functions)
    }

    /// Records which function creates which.
    fn link(&mut self, machine: &Machine, disassembly: &Disassembly) -> Result<()> {
        let mut parents = BTreeMap::new();
        for function in self.by_entry.values() {
            for address in &function.instructions {
                for child in disassembly.instructions[address].closures(machine) {
                    let known = parents.insert(child.ip, function.entry);
                    if known.is_some_and(|parent| parent != function.entry) {
                        return Err(Error::SharedFunction(child.ip));
                    }
                }
            }
        }

        let mut entries = self.by_entry.keys();
        let is_orphan = |entry: &&u32| **entry != self.root && !parents.contains_key(entry);
        if let Some(orphan) = entries.find(is_orphan) {
            return Err(Error::OrphanFunction(*orphan));
        }

        for (child, parent) in parents {
            self.get_mut(child).parent = Some(parent);
            self.get_mut(parent).children.push(child);
        }
        Ok(())
    }

    pub fn get(&self, entry: u32) -> &Function {
        &self.by_entry[&entry]
    }

    /// The function `depth` levels out from `function` in the closure tree.
    pub fn ancestor<'f>(&'f self, function: &'f Function, depth: u32) -> Option<&'f Function> {
        (0..depth).try_fold(function, |function, _| {
            function.parent.map(|parent| self.get(parent))
        })
    }

    fn get_mut(&mut self, entry: u32) -> &mut Function {
        self.by_entry
            .get_mut(&entry)
            .expect("every function created was disassembled")
    }

    /// A program of one function with no instructions.
    #[cfg(test)]
    pub fn single(entry: u32, boundary: u32) -> Self {
        let function = Function {
            entry,
            boundary,
            index: 0,
            parent: None,
            children: Vec::new(),
            instructions: Vec::new(),
        };
        Self {
            by_entry: BTreeMap::from([(entry, function)]),
            root: entry,
        }
    }
}

/// Instructions reachable from `entry` without entering another function.
fn reachable(machine: &Machine, disassembly: &Disassembly, entry: u32) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![entry];

    while let Some(address) = pending.pop() {
        let Some(instruction) = disassembly.instructions.get(&address) else {
            continue;
        };
        if !seen.insert(address) {
            continue;
        }

        let mut loaded = instruction.loaded_addresses(machine);
        loaded.retain(|address| disassembly.labels.contains(address));
        pending.extend(loaded);
        pending.extend(instruction.jump_targets(machine));
        if instruction.falls_through(machine) {
            pending.push(instruction.end());
        }
    }

    seen.into_iter().collect()
}
