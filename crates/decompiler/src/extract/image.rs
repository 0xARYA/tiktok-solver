use crate::extract::pools::StringPool;

/// Everything the virtual machine needs to run, taken out of one bundle.
#[derive(Debug)]
pub struct Image {
    pub byte_order: ByteOrder,
    pub bytecode: Vec<u8>,
    pub handlers: Vec<HandlerSource>,
    pub strings: StringPool,
    pub numbers: Vec<f64>,
    pub entries: Vec<Entry>,
    /// Where the program starts.
    pub start: Entry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    Little,
    Big,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    U8,
    U16,
    U24,
}

impl Width {
    pub fn bytes(self) -> usize {
        match self {
            Width::U8 => 1,
            Width::U16 => 2,
            Width::U24 => 3,
        }
    }
}

/// One handler function with this build's names replaced by the roles in [`crate::extract::names`].
#[derive(Debug)]
pub struct HandlerSource {
    /// The operands the handler reads, in order.
    pub operands: Vec<Width>,
    pub body: String,
    /// Set when the operand layout could not be established; decoding must stop at this opcode.
    pub problem: Option<String>,
}

/// A function entry: where it starts and from which register on its slots are boxed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub ip: u32,
    pub boundary: u32,
}
