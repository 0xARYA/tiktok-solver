use std::collections::{BTreeMap, BTreeSet};

use crate::extract::Entry;
use crate::lift::Machine;

use crate::disassemble::instruction::{DecodeError, Instruction};

/// Everything reached by following control flow from the function entries.
#[derive(Debug, Default)]
pub struct Disassembly {
    pub instructions: BTreeMap<u32, Instruction>,
    /// Function entry address to the register index its boxed slots start at.
    pub functions: BTreeMap<u32, u32>,
    pub labels: BTreeSet<u32>,
    /// Addresses where decoding stopped, with the reason.
    pub failures: BTreeMap<u32, DecodeError>,
    pub bytecode_bytes: u32,
}

impl Disassembly {
    /// Instructions that begin inside the previous one: a sign that a decoded field is wrong.
    pub fn overlaps(&self) -> Vec<u32> {
        let instructions: Vec<&Instruction> = self.instructions.values().collect();
        instructions
            .windows(2)
            .filter(|pair| pair[1].address < pair[0].end())
            .map(|pair| pair[1].address)
            .collect()
    }

    /// The function whose code holds this address: the nearest entry at or before it.
    pub fn function_at(&self, address: u32) -> u32 {
        self.functions
            .range(..=address)
            .next_back()
            .map_or(0, |(entry, _)| *entry)
    }

    /// The register from which on the function's slots are boxed.
    pub fn boundary(&self, function: u32) -> u32 {
        self.functions.get(&function).copied().unwrap_or(0)
    }

    /// `fn_x` for a function's entry, `loc_x` for any other address.
    pub fn label(&self, address: u32) -> String {
        if self.functions.contains_key(&address) {
            function_label(address)
        } else {
            format!("loc_{address:06x}")
        }
    }

    pub fn covered_bytes(&self) -> u32 {
        self.instructions
            .values()
            .map(|instruction| instruction.size)
            .sum()
    }

    /// One line on how much was decoded and whether anything looks wrong.
    pub fn summary(&self) -> String {
        let covered = self.covered_bytes();
        let percent = 100.0 * f64::from(covered) / f64::from(self.bytecode_bytes.max(1));
        format!(
            "{} instructions in {} functions cover {covered} of {} bytes ({percent:.1}%), {} overlaps, {} decode failures",
            self.instructions.len(),
            self.functions.len(),
            self.bytecode_bytes,
            self.overlaps().len(),
            self.failures.len(),
        )
    }
}

pub fn function_label(entry: u32) -> String {
    format!("fn_{entry:06x}")
}

pub fn disassemble(machine: &Machine) -> Disassembly {
    let mut walk = Walk {
        machine,
        disassembly: Disassembly::default(),
        pending: Vec::new(),
        loaded: BTreeSet::new(),
    };
    for entry in &machine.image.entries {
        walk.enter(*entry);
    }

    walk.visit_pending();
    while walk.follow_loaded_addresses() {
        walk.visit_pending();
    }

    walk.disassembly.bytecode_bytes = machine.image.bytecode.len() as u32;
    walk.disassembly
}

struct Walk<'m> {
    machine: &'m Machine,
    disassembly: Disassembly,
    pending: Vec<u32>,
    /// Values that may be code addresses held in registers.
    loaded: BTreeSet<u32>,
}

impl Walk<'_> {
    fn enter(&mut self, entry: Entry) {
        self.disassembly.functions.insert(entry.ip, entry.boundary);
        self.pending.push(entry.ip);
    }

    fn jump(&mut self, target: u32) {
        self.disassembly.labels.insert(target);
        self.pending.push(target);
    }

    fn visit_pending(&mut self) {
        while let Some(address) = self.pending.pop() {
            self.visit(address);
        }
    }

    fn visit(&mut self, address: u32) {
        let is_visited = self.disassembly.instructions.contains_key(&address)
            || self.disassembly.failures.contains_key(&address);
        if is_visited {
            return;
        }

        let instruction = match Instruction::decode(self.machine, address) {
            Ok(instruction) => instruction,
            Err(error) => {
                self.disassembly.failures.insert(address, error);
                return;
            }
        };
        self.follow(&instruction);
        self.disassembly.instructions.insert(address, instruction);
    }

    fn follow(&mut self, instruction: &Instruction) {
        for target in instruction.jump_targets(self.machine) {
            self.jump(target);
        }
        for entry in instruction.closures(self.machine) {
            self.enter(entry);
        }

        self.loaded
            .extend(instruction.loaded_addresses(self.machine));

        if instruction.falls_through(self.machine) {
            self.pending.push(instruction.end());
        }
    }

    /// Treats a loaded value as a code address when it lands on bytes no instruction covers.
    /// Returns whether any such address was queued.
    fn follow_loaded_addresses(&mut self) -> bool {
        let in_bytecode = |address: &u32| (*address as usize) < self.machine.image.bytecode.len();
        let unreached: Vec<u32> = self
            .loaded
            .iter()
            .copied()
            .filter(|address| in_bytecode(address) && !self.is_covered(*address))
            .collect();

        for address in &unreached {
            self.jump(*address);
        }

        !unreached.is_empty()
    }

    fn is_covered(&self, address: u32) -> bool {
        let is_in_instruction = self
            .disassembly
            .instructions
            .range(..=address)
            .next_back()
            .is_some_and(|(_, instruction)| address < instruction.end());
        is_in_instruction || self.disassembly.failures.contains_key(&address)
    }
}
