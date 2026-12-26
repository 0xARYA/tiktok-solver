use oxc::allocator::Allocator;

use crate::error::Result;
use crate::syntax::edit::Edits;
use crate::syntax::script::Script;

/// Reads a script and gives the changes to make to it.
pub type Pass = fn(&Script) -> Edits;

/// The source as the pass changes it. The pass runs again on its own result until it finds
/// nothing more to change, `rounds` times at most.
pub fn rewrite(source: &str, pass: Pass, rounds: usize) -> Result<String> {
    let mut source = source.to_string();

    for _ in 0..rounds {
        let allocator = Allocator::default();
        let edits = pass(&Script::parse(&allocator, &source)?);
        if edits.is_empty() {
            break;
        }

        source = edits.apply_all(&source)?;
    }

    Ok(source)
}
