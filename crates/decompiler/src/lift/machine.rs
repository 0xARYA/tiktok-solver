use crate::extract::{Entry, Image, Width};

use crate::lift::mnemonic::Mnemonic;
use crate::lift::operand::Operand;

/// A bundle's virtual machine with every handler lifted to operations.
#[derive(Debug)]
pub struct Machine {
    pub image: Image,
    pub handlers: Vec<Handler>,
}

/// One opcode: the operands it reads, in order, and the primitive operations it performs.
#[derive(Debug)]
pub struct Handler {
    pub operands: Vec<Width>,
    pub operations: Vec<Operation>,
    pub flow: Flow,
    pub closures: Vec<Closure>,
    /// Set when the operand layout could not be established; decoding must stop at this opcode.
    pub problem: Option<String>,
}

/// One primitive operation: a mnemonic and its operands, destination first.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub mnemonic: Mnemonic,
    pub operands: Vec<Operand>,
}

impl Operation {
    pub fn new(mnemonic: Mnemonic, operands: Vec<Operand>) -> Self {
        Self { mnemonic, operands }
    }

    /// The JavaScript the operation carries verbatim, if it carries any.
    pub fn source(&self) -> Option<&str> {
        self.operands.iter().find_map(|operand| match operand {
            Operand::Source(source) => Some(source.as_str()),
            _ => None,
        })
    }
}

#[derive(Debug, Default)]
pub struct Flow {
    pub falls_through: bool,
    /// Operands the handler may assign to the instruction pointer.
    pub jumps: Vec<usize>,
    /// Operands naming a register the handler always writes; writing register 4 returns.
    pub written_registers: Vec<usize>,
}

/// A function the handler creates: a re-entry into the dispatcher at `ip`.
#[derive(Debug, Clone, Copy)]
pub enum Closure {
    Operands { ip: usize, boundary: usize },
    Fixed(Entry),
}
