use std::collections::{BTreeMap, BTreeSet};

use crate::disassemble::Value;
use crate::lift::Operation;

use crate::disassemble::walk::Disassembly;

/// The constants the straight-line code so far has loaded into a function's own registers. Shared
/// registers can change behind any call, so they are never tracked.
#[derive(Default)]
pub struct Known {
    boundary: u32,
    constants: BTreeMap<u32, Value>,
}

impl Known {
    /// Goes on at the next instruction in address order.
    /// Code can arrive at a function's entry or a jump's target from elsewhere, so nothing is known there.
    pub fn arrive(&mut self, address: u32, disassembly: &Disassembly, targets: &BTreeSet<u32>) {
        let is_entry = disassembly.functions.contains_key(&address);
        if is_entry {
            self.boundary = disassembly.boundary(address);
        }

        if is_entry || targets.contains(&address) {
            self.constants.clear();
        }
    }

    /// The constant a register holds.
    pub fn held_by(&self, value: &Value) -> Option<&Value> {
        match value {
            Value::Register(register) => self.constants.get(register),
            _ => None,
        }
    }

    /// Takes in what an operation does to the registers it writes.
    pub fn follow(&mut self, operation: &Operation, values: &[Value]) {
        let changed = if operation.mnemonic.is_update() {
            values
        } else {
            &values[..values.len().min(1)]
        };
        for value in changed {
            if let Value::Register(register) = value {
                self.constants.remove(register);
            }
        }

        if let [Value::Register(register), constant] = values
            && operation.mnemonic.is_constant_load()
            && *register < self.boundary
        {
            self.constants.insert(*register, constant.clone());
        }
    }
}
