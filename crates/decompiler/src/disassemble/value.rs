/// An operand with one instruction's values filled in.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Register(u32),
    /// An immediate wide enough to be a code address. It may also be a plain number.
    Address(u32),
    Integer(u32),
    Literal(String),
    String(String),
    Number(f64),
    Global(String),
    Source(String),
    Discard,
}

impl Value {
    /// The number, where it can be a code address.
    pub fn address(&self) -> Option<u32> {
        match self {
            Self::Address(address) | Self::Integer(address) => Some(*address),
            _ => None,
        }
    }
}
