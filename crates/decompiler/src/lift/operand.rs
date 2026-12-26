/// An argument of an operation, as the handler states it: mostly in terms of the
/// instruction's operands, which are only known once an instruction is decoded.
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    /// A register, read or written through its box when it has one.
    Register(Index),
    /// The value of the instruction's operand with this number.
    Immediate(usize),
    /// A JavaScript literal, as source text.
    Literal(String),
    /// A string of the pool, decrypted with another pool entry as key.
    String { cipher: Index, key: Index },
    /// An entry of the number pool.
    Number(Index),
    /// A property of the global object, named outright.
    Global(String),
    /// JavaScript kept as written; `__opN__` in it stands for operand N.
    Source(String),
    /// The destination of an operation whose result is dropped.
    Discard,
}

/// A register or pool index: fixed by the handler, or supplied by an instruction operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Index {
    Fixed(u32),
    Operand(usize),
}
