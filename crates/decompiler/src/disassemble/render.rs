//! Turns decoded instructions into listing text.

use std::iter;

use crate::disassemble::Value;
use crate::lift::{Machine, Mnemonic, Operation, registers};

use crate::disassemble::facts::{Facts, is_label, is_name};
use crate::disassemble::instruction::Instruction;
use crate::disassemble::known::Known;
use crate::disassemble::walk::Disassembly;

const MNEMONIC_WIDTH: usize = 11;
/// How many jump-only blocks a jump is followed through before the listing stops looking.
const MAX_JUMP_CHAIN: usize = 8;

pub struct Renderer<'m> {
    machine: &'m Machine,
    disassembly: &'m Disassembly,
    facts: Facts,
    /// The function being rendered.
    function: u32,
    known: Known,
}

impl<'m> Renderer<'m> {
    pub fn new(machine: &'m Machine, disassembly: &'m Disassembly) -> Self {
        Self {
            machine,
            disassembly,
            facts: Facts::of(machine, disassembly),
            function: 0,
            known: Known::default(),
        }
    }

    pub fn is_target(&self, address: u32) -> bool {
        self.facts.targets.contains(&address)
    }

    /// Goes on at the next instruction in address order. At a function's entry, gives what is to be
    /// said of the function: `; boxed rN+, made by fn_x`.
    pub fn arrive(&mut self, address: u32) -> Option<String> {
        self.known
            .arrive(address, self.disassembly, &self.facts.targets);
        let boundary = self.disassembly.functions.get(&address)?;
        self.function = address;

        let header = format!("; boxed r{boundary}+");
        Some(match self.facts.makers.get(&address) {
            Some(maker) if *maker != address => {
                format!("{header}, made by {}", self.disassembly.label(*maker))
            }
            _ => header,
        })
    }

    /// The instruction's operations, one per line, without those that say nothing.
    pub fn instruction(&mut self, instruction: &Instruction) -> Vec<String> {
        let mut lines = Vec::new();
        for operation in instruction.operations(self.machine) {
            let values = instruction.values(self.machine, operation);
            if !self.is_idle(instruction, operation, &values) {
                lines.push(self.operation(instruction, operation, &values));
            }

            self.known.follow(operation, &values);
        }

        lines
    }

    /// Whether the operation only jumps to the next instruction, moves a register to itself, or
    /// loads a string into a register that is only ever shown as the property name it holds.
    fn is_idle(&self, instruction: &Instruction, operation: &Operation, values: &[Value]) -> bool {
        match (operation.mnemonic, values) {
            (Mnemonic::Jump, [target]) => target.address() == Some(instruction.end()),
            // Writing the return register returns, even when it writes what is already there.
            (Mnemonic::Move, [destination, source]) => {
                destination == source && *destination != Value::Register(registers::RETURN)
            }
            (Mnemonic::LoadString, [Value::Register(register), _]) => self
                .facts
                .names_only
                .get(&self.function)
                .is_some_and(|names_only| names_only.contains(register)),
            _ => false,
        }
    }

    fn operation(
        &self,
        instruction: &Instruction,
        operation: &Operation,
        values: &[Value],
    ) -> String {
        let mut texts = self.texts(values);
        if let Some(key) = operation.mnemonic.key_operand()
            && let Some(name) = self.known_text(&values[key])
        {
            texts[key] = name;
        }

        let returns = values.first() == Some(&Value::Register(registers::RETURN));
        let own_name = operation.mnemonic.name();
        let (name, texts) = match operation.mnemonic {
            Mnemonic::Native => (own_name, vec![native_label(instruction.opcode)]),
            Mnemonic::Move | Mnemonic::LoadConstant | Mnemonic::LoadString if returns => {
                (Mnemonic::Return.name(), texts[1..].to_vec())
            }
            Mnemonic::LoadConstant if is_label(&values[1], self.disassembly) => {
                (own_name, vec![texts[0].clone(), self.label(&values[1])])
            }
            Mnemonic::Upvalue => (own_name, self.upvalue(values, &texts).unwrap_or(texts)),
            Mnemonic::Jump => (own_name, vec![self.jump(&values[0])]),
            Mnemonic::Branch => self.branch(instruction, values),
            Mnemonic::Closure => (own_name, vec![texts[0].clone(), self.label(&values[1])]),
            Mnemonic::Call | Mnemonic::Apply | Mnemonic::New => {
                (own_name, invocation(operation.mnemonic, &texts))
            }
            _ => (own_name, texts),
        };

        let text = format!("{name:<MNEMONIC_WIDTH$}{}", texts.join(", "));
        let returns_silently = returns && name != Mnemonic::Return.name();
        let note = if returns_silently { "    ; return" } else { "" };
        format!("{}{note}", text.trim_end())
    }

    /// `UPVALUE r, depth, source` as `UPVALUE r, fn_x.source`: the function `depth` levels up.
    fn upvalue(&self, values: &[Value], texts: &[String]) -> Option<Vec<String>> {
        let [_, Value::Integer(depth), Value::Register(source)] = values else {
            return None;
        };

        let mut owner = self.function;
        for _ in 0..*depth {
            owner = *self.facts.makers.get(&owner)?;
        }

        let owner = self.disassembly.label(owner);
        Some(vec![texts[0].clone(), format!("{owner}.r{source}")])
    }

    /// The label a jump goes to, and where control ends up when that block only jumps on.
    fn jump(&self, target: &Value) -> String {
        let label = self.label(target);
        let start = target.address();
        let end = iter::successors(start, |address| self.only_jumps_to(*address))
            .take(MAX_JUMP_CHAIN + 1)
            .last();
        match end {
            Some(end) if Some(end) != start => {
                format!("{label}    ; on to {}", self.disassembly.label(end))
            }
            _ => label,
        }
    }

    /// The target, when the instruction at this address does nothing but jump.
    fn only_jumps_to(&self, at: u32) -> Option<u32> {
        let instruction = self.disassembly.instructions.get(&at)?;
        let [only] = instruction.operations(self.machine) else {
            return None;
        };
        if only.mnemonic != Mnemonic::Jump {
            return None;
        }

        instruction.values(self.machine, only).first()?.address()
    }

    /// What a register is known to hold, written the way an operand reads best:
    /// a string as itself, a code address as its label.
    fn known_text(&self, value: &Value) -> Option<String> {
        let constant = self.known.held_by(value)?;
        is_name(constant, self.disassembly).then(|| match constant {
            text @ Value::String(_) => self.value(text),
            target => self.label(target),
        })
    }

    /// A destination is always shown as a register, even one that reads as a constant elsewhere.
    fn texts(&self, values: &[Value]) -> Vec<String> {
        values
            .iter()
            .enumerate()
            .map(|(position, value)| match value {
                Value::Register(register) if position == 0 => format!("r{register}"),
                _ => self.value(value),
            })
            .collect()
    }

    fn value(&self, value: &Value) -> String {
        match value {
            Value::Register(register) => self.register(*register),
            Value::Address(address) => format!("0x{address:06x}"),
            Value::Integer(number) => number.to_string(),
            Value::Number(number) => number.to_string(),
            Value::String(text) => format!("{text:?}"),
            Value::Literal(text) | Value::Global(text) | Value::Source(text) => text.clone(),
            Value::Discard => "_".to_string(),
        }
    }

    /// Preloaded registers are shown by value while their function never overwrites them;
    /// `this` stays a register.
    fn register(&self, register: u32) -> String {
        let constants = self.facts.constants.get(&self.function);
        if let Some(constant) = constants.and_then(|constants| constants.get(&register)) {
            return self.value(constant);
        }

        let written = self.facts.written.get(&self.function);
        let is_written = written.is_some_and(|written| written.contains(&register));
        match registers::preloaded(register) {
            Some(constant) if register != registers::THIS && !is_written => constant.to_string(),
            _ => format!("r{register}"),
        }
    }

    /// `BR test, taken, otherwise`, shortened when one side is the next instruction.
    fn branch(&self, instruction: &Instruction, values: &[Value]) -> (&'static str, Vec<String>) {
        let test = self.value(&values[0]);
        let (taken, otherwise) = (&values[1], &values[2]);
        let next = Value::Address(instruction.end());

        if *otherwise == next {
            ("JT", vec![test, self.label(taken)])
        } else if *taken == next {
            ("JF", vec![test, self.label(otherwise)])
        } else {
            let operands = vec![test, self.label(taken), self.label(otherwise)];
            (Mnemonic::Branch.name(), operands)
        }
    }

    /// The label of a code address.
    fn label(&self, value: &Value) -> String {
        match value.address() {
            Some(address) => self.disassembly.label(address),
            None => self.value(value),
        }
    }
}

pub fn native_label(opcode: u16) -> String {
    format!("native_{opcode}")
}

/// `destination, callee, receiver, arguments...` as `destination, callee(arguments...) this=receiver`.
/// The receiver is left out when it is `undefined`; `NEW` has none.
fn invocation(mnemonic: Mnemonic, texts: &[String]) -> Vec<String> {
    let (destination, callee, rest) = (&texts[0], &texts[1], &texts[2..]);
    let (receiver, parameters) = match rest.split_first() {
        Some((receiver, parameters)) if mnemonic != Mnemonic::New => (Some(receiver), parameters),
        _ => (None, rest),
    };

    let call = format!("{callee}({})", parameters.join(", "));
    let call = match receiver {
        Some(receiver) if receiver != "undefined" => format!("{call} this={receiver}"),
        _ => call,
    };
    vec![destination.clone(), call]
}
