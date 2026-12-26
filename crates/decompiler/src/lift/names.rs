//! Names handler code is written in while it is being lifted.

pub use crate::extract::names::*;

/// `STR[cipher][key]` is the decrypted pool string for that pair of pool indices.
pub const DECRYPTED: &str = "STR";
/// `closure(ip, boundary)` is a function that re-enters the dispatcher at `ip`.
pub const CLOSURE: &str = "closure";
