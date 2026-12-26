//! Parsing, editing and printing JavaScript.

mod edit;
mod format;
mod regions;
mod rewrite;
mod script;
mod spelling;

pub use edit::Edits;
pub use format::format;
pub use regions::Regions;
pub use rewrite::{Pass, rewrite};
pub use script::{Script, binding_name, binding_symbol, is_named};
pub use spelling::{is_identifier, is_reserved_word, string_literal};
