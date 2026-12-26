//! Finds the register virtual machine in a ByteDance web bundle and takes it out.

mod bytecode;
mod entries;
mod image;
mod locate;
pub mod names;
mod normalize;
mod pools;

use oxc::allocator::Allocator;
use oxc::ast::ast::ArrayExpressionElement;

use crate::error::{Error, Result};
use crate::syntax::Script;
use locate::Layout;

pub use image::*;
pub use locate::Role;

pub fn extract(source: &str) -> Result<Image> {
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, source)?;

    let layout = locate::layout(&script)?;
    let dispatcher_calls = entries::dispatcher_calls(&script, &layout);

    Ok(Image {
        byte_order: layout.dispatcher.byte_order,
        bytecode: bytecode::decode(layout.bytecode)?,
        handlers: handlers(&script, &layout)?,
        strings: pools::strings(&script, layout.strings)?,
        numbers: layout
            .numbers
            .map(pools::numbers)
            .transpose()?
            .unwrap_or_default(),
        entries: entries::fixed(&dispatcher_calls),
        start: entries::start(&dispatcher_calls)?,
    })
}

fn handlers(script: &Script, layout: &Layout) -> Result<Vec<HandlerSource>> {
    layout
        .handlers
        .elements
        .iter()
        .map(|element| match element {
            ArrayExpressionElement::FunctionExpression(function) => {
                Ok(normalize::handler(script, layout, function))
            }
            _ => Err(Error::Shape("handler table entry is not a function".into())),
        })
        .collect()
}
