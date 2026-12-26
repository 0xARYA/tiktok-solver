use crate::extract::image::Width;

/// What a name declared beside the dispatcher is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Operand(Width),
    Read,
    Write,
    RawRead,
    RawWrite,
    PostIncrement,
    PostDecrement,
    Cell,
    Unwind,
    Enter,
    Halt,
    Strings,
    Numbers,
    Cache,
    Decrypt,
    Global,
    TypeOf,
}

impl Role {
    /// The name handler source gives whatever has this role.
    pub fn name(self) -> &'static str {
        match self {
            Role::Operand(_) => "operand",
            Role::Read => "read",
            Role::Write => "write",
            Role::RawRead => "raw_read",
            Role::RawWrite => "raw_write",
            Role::PostIncrement => "post_increment",
            Role::PostDecrement => "post_decrement",
            Role::Cell => "cell",
            Role::Unwind => "unwind",
            Role::Enter => "enter",
            Role::Halt => "HALT",
            Role::Strings => "STRINGS",
            Role::Numbers => "NUMBERS",
            Role::Cache => "CACHE",
            Role::Decrypt => "decrypt",
            Role::Global => "GLOBAL",
            Role::TypeOf => "type_of",
        }
    }
}
