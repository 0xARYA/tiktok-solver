//! Which names can be written bare in the output.

use crate::extract::Role;
use crate::syntax::{is_identifier, is_reserved_word};

use crate::decompile::ir::Expr;
use crate::decompile::runtime::{DEFINE, KEYS, LOOKUP};

/// The property name a key stands for, when it can be written as `.name`.
pub(super) fn property_name(key: &Expr) -> Option<&str> {
    let Expr::Literal(literal) = key else {
        return None;
    };
    let name = literal.strip_prefix('"')?.strip_suffix('"')?;
    (is_identifier(name) && !is_reserved_word(name)).then_some(name)
}

/// Whether a global can be written as a bare name: nothing the output declares may shadow it,
/// and the name must not mean something else to the language when written bare.
pub(super) fn is_plain_global(name: &str) -> bool {
    let is_special = ["arguments", "eval"].contains(&name);
    let is_declared = [
        LOOKUP,
        KEYS,
        DEFINE,
        Role::TypeOf.name(),
        Role::Halt.name(),
        Role::Global.name(),
        Role::Cache.name(),
    ]
    .contains(&name);

    let could_be_generated = name.contains('$')
        || ["r", "b", "fn", "to", "loop"].iter().any(|prefix| {
            let rest = name.strip_prefix(prefix).unwrap_or_default();
            rest.starts_with(|next: char| next.is_ascii_digit() || next == '_')
        });

    // Minified locals of the bundle's own functions are one or two characters long.
    is_identifier(name)
        && !is_reserved_word(name)
        && name.len() >= 3
        && !could_be_generated
        && !is_special
        && !is_declared
}
