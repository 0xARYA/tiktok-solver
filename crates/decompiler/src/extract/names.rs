//! Names a normalized handler is written in.

/// The object the dispatcher keeps one activation of a function in.
pub const FRAME: &str = "frame";
pub const FRAME_IP: &str = "ip";
pub const FRAME_PARENT: &str = "parent";
/// The first register whose value sits in a box, `{ v: value }`.
pub const FRAME_BOUNDARY: &str = "boundary";
pub const FRAME_REGISTERS: &str = "regs";
pub const FRAME_TRIES: &str = "tries";
/// The completions held back while a `finally` block runs.
pub const FRAME_PENDING: &str = "pending";

/// `REG[n]` is register n, read or written through its box when it has one.
pub const REGISTERS: &str = "REG";

/// `STATE<n>` is an outer variable that only the handlers use.
const STATE_PREFIX: &str = "STATE";

/// Operand placeholders are `__op<index>__`.
pub const OPERAND_PREFIX: &str = "__op";
const OPERAND_SUFFIX: &str = "__";

pub fn state(index: usize) -> String {
    format!("{STATE_PREFIX}{index}")
}

pub fn is_state(name: &str) -> bool {
    let index = name.strip_prefix(STATE_PREFIX).unwrap_or_default();
    !index.is_empty() && index.bytes().all(|digit| digit.is_ascii_digit())
}

/// The placeholder standing for the handler's operand number `index`.
pub fn operand(index: usize) -> String {
    format!("{OPERAND_PREFIX}{index}{OPERAND_SUFFIX}")
}

pub fn operand_index(name: &str) -> Option<usize> {
    name.strip_prefix(OPERAND_PREFIX)?
        .strip_suffix(OPERAND_SUFFIX)?
        .parse()
        .ok()
}
