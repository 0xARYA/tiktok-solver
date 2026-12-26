//! The registers the dispatcher fills before a function's first instruction.

pub const TRUE: u32 = 2;
pub const FALSE: u32 = 3;
/// Writing this register ends the function with the value written.
pub const RETURN: u32 = 4;
pub const THIS: u32 = 5;
pub const ARGUMENTS: u32 = 6;

/// The JavaScript a register holds until something overwrites it.
pub fn preloaded(register: u32) -> Option<&'static str> {
    match register {
        0 => Some("null"),
        1 => Some("undefined"),
        TRUE => Some("true"),
        FALSE => Some("false"),
        THIS => Some("this"),
        ARGUMENTS => Some("arguments"),
        _ => None,
    }
}
