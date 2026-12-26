use std::collections::{BTreeMap, BTreeSet};

use crate::disassemble::Value;
use crate::lift::{Machine, Operation};

use crate::disassemble::instruction::Instruction;
use crate::disassemble::known::Known;
use crate::disassemble::walk::Disassembly;

type PerFunction<T> = BTreeMap<u32, T>;

/// What has to be known of the whole program before any of its code can be listed.
pub struct Facts {
    /// Addresses some instruction names as a place to go.
    pub targets: BTreeSet<u32>,
    /// The function that makes each function.
    pub makers: PerFunction<u32>,
    /// The registers that appear as some operation's first operand: a superset of those written.
    pub written: PerFunction<BTreeSet<u32>>,
    /// The registers that hold one constant throughout: loaded once, before any read, and never
    /// written again. They read better as that value.
    pub constants: PerFunction<BTreeMap<u32, Value>>,
    /// The registers that only ever hold a property name shown where it is used. The loads into
    /// them carry nothing a reader needs.
    pub names_only: PerFunction<BTreeSet<u32>>,
}

impl Facts {
    pub fn of(machine: &Machine, disassembly: &Disassembly) -> Self {
        let targets = targets(machine, disassembly);
        Self {
            makers: makers(machine, disassembly),
            written: written(machine, disassembly),
            constants: constants(machine, disassembly),
            names_only: names_only(machine, disassembly, &targets),
            targets,
        }
    }
}

/// Whether a constant is shown in place of the register that holds it: a string or a label.
pub fn is_name(value: &Value, disassembly: &Disassembly) -> bool {
    matches!(value, Value::String(_)) || is_label(value, disassembly)
}

pub fn is_label(value: &Value, disassembly: &Disassembly) -> bool {
    value
        .address()
        .is_some_and(|address| disassembly.labels.contains(&address))
}

/// Not counting the instruction after a jump, which it reaches anyway.
fn targets(machine: &Machine, disassembly: &Disassembly) -> BTreeSet<u32> {
    let mut targets = BTreeSet::new();
    for instruction in disassembly.instructions.values() {
        let mut jumps = instruction.jump_targets(machine);
        jumps.retain(|target| *target != instruction.end());
        targets.extend(jumps);
        targets.extend(instruction.loaded_addresses(machine));
    }

    &targets & &disassembly.labels
}

fn makers(machine: &Machine, disassembly: &Disassembly) -> PerFunction<u32> {
    let mut makers = BTreeMap::new();
    for instruction in disassembly.instructions.values() {
        let maker = disassembly.function_at(instruction.address);
        for made in instruction.closures(machine) {
            makers.insert(made.ip, maker);
        }
    }

    makers
}

fn written(machine: &Machine, disassembly: &Disassembly) -> PerFunction<BTreeSet<u32>> {
    let mut written: PerFunction<BTreeSet<u32>> = BTreeMap::new();
    for (function, _, _, values) in operations(machine, disassembly) {
        if let Some(Value::Register(register)) = values.first() {
            written.entry(function).or_default().insert(*register);
        }
    }

    written
}

/// Shared registers are left out: another function may write them.
fn constants(machine: &Machine, disassembly: &Disassembly) -> PerFunction<BTreeMap<u32, Value>> {
    let mut uses: BTreeMap<(u32, u32), RegisterUses> = BTreeMap::new();
    for (function, instruction, operation, values) in operations(machine, disassembly) {
        let destinations = usize::from(operation.mnemonic.has_destination());
        for (position, value) in values.iter().enumerate() {
            let Value::Register(register) = value else {
                continue;
            };

            let uses = uses.entry((function, *register)).or_default();
            if position < destinations || operation.mnemonic.is_update() {
                let constant = loaded_constant(operation, &values);
                uses.writes.push((instruction.address, constant));
            }
            if position >= destinations {
                uses.first_read.get_or_insert(instruction.address);
            }
        }
    }

    let mut constants: PerFunction<BTreeMap<u32, Value>> = BTreeMap::new();
    for ((function, register), uses) in uses {
        if register < disassembly.boundary(function)
            && let Some(constant) = uses.constant()
        {
            let constants = constants.entry(function).or_default();
            constants.insert(register, constant.clone());
        }
    }

    constants
}

/// How a function uses one of its registers.
#[derive(Default)]
struct RegisterUses {
    /// Where the register is written, and the constant it gets if the write is a plain load.
    writes: Vec<(u32, Option<Value>)>,
    first_read: Option<u32>,
}

impl RegisterUses {
    /// The constant the register holds whenever it is read.
    fn constant(&self) -> Option<&Value> {
        let [(loaded_at, Some(constant))] = self.writes.as_slice() else {
            return None;
        };
        let is_loaded_first = self.first_read.is_none_or(|read| read > *loaded_at);
        is_loaded_first.then_some(constant)
    }
}

/// The number or string a load puts in its register.
fn loaded_constant(operation: &Operation, values: &[Value]) -> Option<Value> {
    match values {
        [
            _,
            constant @ (Value::Integer(_) | Value::Number(_) | Value::String(_)),
        ] if operation.mnemonic.is_constant_load() => Some(constant.clone()),
        _ => None,
    }
}

/// Every operation with the function it is in and its operands' values.
fn operations<'d>(
    machine: &'d Machine,
    disassembly: &'d Disassembly,
) -> impl Iterator<Item = (u32, &'d Instruction, &'d Operation, Vec<Value>)> {
    disassembly
        .instructions
        .values()
        .flat_map(move |instruction| {
            let function = disassembly.function_at(instruction.address);
            instruction
                .operations(machine)
                .iter()
                .map(move |operation| {
                    let values = instruction.values(machine, operation);
                    (function, instruction, operation, values)
                })
        })
}

/// Follows the code as the listing will.
fn names_only(
    machine: &Machine,
    disassembly: &Disassembly,
    targets: &BTreeSet<u32>,
) -> PerFunction<BTreeSet<u32>> {
    let mut shown: PerFunction<BTreeSet<u32>> = BTreeMap::new();
    let mut needed: PerFunction<BTreeSet<u32>> = BTreeMap::new();
    let mut known = Known::default();

    for instruction in disassembly.instructions.values() {
        let function = disassembly.function_at(instruction.address);
        known.arrive(instruction.address, disassembly, targets);

        for operation in instruction.operations(machine) {
            let values = instruction.values(machine, operation);
            let destinations = usize::from(operation.mnemonic.has_destination());
            for (position, value) in values.iter().enumerate().skip(destinations) {
                let Value::Register(register) = value else {
                    continue;
                };

                let is_shown = operation.mnemonic.key_operand() == Some(position)
                    && known
                        .held_by(value)
                        .is_some_and(|constant| is_name(constant, disassembly));
                let uses = if is_shown { &mut shown } else { &mut needed };
                uses.entry(function).or_default().insert(*register);
            }

            known.follow(operation, &values);
        }
    }

    for (function, shown) in &mut shown {
        let needed = needed.remove(function).unwrap_or_default();
        shown.retain(|register| !needed.contains(register));
    }

    shown
}
