//! Undoes the source-level obfuscation some bundles wrap around the virtual machine.

mod constants;
mod function_tables;
mod indexed;
mod strings;

use crate::error::Result;
use crate::syntax::{Pass, rewrite};

/// Later passes read what earlier ones uncover.
const PASSES: &[Pass] = &[strings::inline, constants::inline, function_tables::split];

/// The script with its indirections resolved; one without any comes back unchanged.
pub fn deobfuscate(source: &str) -> Result<String> {
    let mut source = source.to_string();

    for pass in PASSES {
        source = rewrite(&source, *pass, 1)?;
    }

    Ok(source)
}
