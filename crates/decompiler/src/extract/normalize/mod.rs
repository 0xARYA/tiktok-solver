//! Rewrites handler functions from this build's names into role names.

mod frames;
mod rewrite;

use oxc::ast::ast::Function;

use crate::extract::image::HandlerSource;
use crate::extract::locate::Layout;
use crate::syntax::Script;

/// The handler with its names replaced, or as the bundle has it when that fails.
pub fn handler<'a>(
    script: &Script<'a>,
    layout: &Layout<'a>,
    function: &Function<'a>,
) -> HandlerSource {
    rewrite::rewrite(script, layout, function).unwrap_or_else(|error| HandlerSource {
        operands: Vec::new(),
        body: script.text(function.span).to_string(),
        problem: Some(error.to_string()),
    })
}
