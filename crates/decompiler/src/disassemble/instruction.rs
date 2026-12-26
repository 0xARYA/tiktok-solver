use crate::disassemble::Value;
use crate::extract::{ByteOrder, Entry, Width};
use crate::lift::{Closure, Handler, Index, Machine, Operand, Operation, names, registers};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("address is past the end of the bytecode")]
    OutOfBounds,
    #[error("opcode {0} has no handler")]
    UnknownOpcode(u16),
    #[error("handler {opcode} cannot be decoded: {reason}")]
    OpaqueHandler { opcode: u16, reason: String },
}

#[derive(Debug, Clone)]
pub struct Instruction {
    pub address: u32,
    pub opcode: u16,
    pub operands: Vec<u32>,
    pub size: u32,
}

impl Instruction {
    pub fn decode(machine: &Machine, address: u32) -> Result<Self, DecodeError> {
        let mut reader = Reader {
            machine,
            position: address as usize,
        };
        let opcode = reader.read(Width::U16)? as u16;

        let handler = machine
            .handlers
            .get(opcode as usize)
            .ok_or(DecodeError::UnknownOpcode(opcode))?;
        if let Some(reason) = &handler.problem {
            return Err(DecodeError::OpaqueHandler {
                opcode,
                reason: reason.clone(),
            });
        }

        let operands = handler
            .operands
            .iter()
            .map(|width| reader.read(*width))
            .collect::<Result<_, _>>()?;

        Ok(Self {
            address,
            opcode,
            operands,
            size: (reader.position - address as usize) as u32,
        })
    }

    pub fn end(&self) -> u32 {
        self.address + self.size
    }

    pub fn handler<'m>(&self, machine: &'m Machine) -> &'m Handler {
        &machine.handlers[self.opcode as usize]
    }

    /// Functions this instruction creates.
    pub fn closures(&self, machine: &Machine) -> Vec<Entry> {
        let entry = |closure: &Closure| match *closure {
            Closure::Operands { ip, boundary } => Entry {
                ip: self.operands[ip],
                boundary: self.operands[boundary],
            },
            Closure::Fixed(entry) => entry,
        };
        self.handler(machine).closures.iter().map(entry).collect()
    }

    /// Operands the handler may jump to.
    pub fn jump_targets(&self, machine: &Machine) -> Vec<u32> {
        self.handler(machine)
            .flow
            .jumps
            .iter()
            .map(|operand| self.operands[*operand])
            .collect()
    }

    /// Three-byte operands used as plain values. Each is either a number or a code address
    /// kept in a register for later, such as a catch target.
    pub fn loaded_addresses(&self, machine: &Machine) -> Vec<u32> {
        let handler = self.handler(machine);
        let is_control = |operand: usize| {
            let enters = |closure: &Closure| matches!(closure, Closure::Operands { ip, .. } if *ip == operand);
            handler.flow.jumps.contains(&operand) || handler.closures.iter().any(enters)
        };

        handler
            .operands
            .iter()
            .zip(&self.operands)
            .enumerate()
            .filter(|(operand, (width, _))| **width == Width::U24 && !is_control(*operand))
            .map(|(_, (_, value))| *value)
            .collect()
    }

    pub fn returns(&self, machine: &Machine) -> bool {
        self.handler(machine)
            .flow
            .written_registers
            .iter()
            .any(|operand| self.operands[*operand] == registers::RETURN)
    }

    /// Whether the next instruction in memory can run after this one.
    pub fn falls_through(&self, machine: &Machine) -> bool {
        self.handler(machine).flow.falls_through && !self.returns(machine)
    }

    pub fn operations<'m>(&self, machine: &'m Machine) -> &'m [Operation] {
        &self.handler(machine).operations
    }

    /// The operation's operands with this instruction's values filled in.
    pub fn values(&self, machine: &Machine, operation: &Operation) -> Vec<Value> {
        operation
            .operands
            .iter()
            .map(|operand| {
                self.resolve(machine, operand)
                    .unwrap_or(Value::Literal("?".into()))
            })
            .collect()
    }

    /// The operand with this instruction's values filled in, or `None` when a pool index is out of range.
    pub fn resolve(&self, machine: &Machine, operand: &Operand) -> Option<Value> {
        let image = &machine.image;
        let index = |index: &Index| match index {
            Index::Fixed(value) => *value,
            Index::Operand(operand) => self.operands[*operand],
        };

        Some(match operand {
            Operand::Register(register) => Value::Register(index(register)),
            Operand::Immediate(operand) => {
                let value = self.operands[*operand];
                match self.handler(machine).operands[*operand] {
                    Width::U24 => Value::Address(value),
                    Width::U8 | Width::U16 => Value::Integer(value),
                }
            }
            Operand::Literal(text) => Value::Literal(text.clone()),
            Operand::String { cipher, key } => {
                let (cipher, key) = (index(cipher) as usize, index(key) as usize);
                Value::String(image.strings.decrypt(cipher, key)?)
            }
            Operand::Number(entry) => Value::Number(*image.numbers.get(index(entry) as usize)?),
            Operand::Global(name) => Value::Global(name.clone()),
            Operand::Source(source) => Value::Source(self.fill_operands(source)),
            Operand::Discard => Value::Discard,
        })
    }

    /// Replaces each `__opN__` in source text with operand N.
    fn fill_operands(&self, source: &str) -> String {
        let mut filled = source.to_string();
        for (operand, value) in self.operands.iter().enumerate() {
            filled = filled.replace(&names::operand(operand), &value.to_string());
        }

        filled
    }
}

struct Reader<'m> {
    machine: &'m Machine,
    position: usize,
}

impl Reader<'_> {
    fn read(&mut self, width: Width) -> Result<u32, DecodeError> {
        let end = self.position + width.bytes();
        let bytes = self
            .machine
            .image
            .bytecode
            .get(self.position..end)
            .ok_or(DecodeError::OutOfBounds)?;
        self.position = end;

        let fold = |value: u32, byte: &u8| (value << 8) | u32::from(*byte);
        Ok(match self.machine.image.byte_order {
            ByteOrder::Big => bytes.iter().fold(0, fold),
            ByteOrder::Little => bytes.iter().rev().fold(0, fold),
        })
    }
}
