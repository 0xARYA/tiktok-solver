//! Lifts the handlers of an extracted virtual machine from JavaScript to primitive operations.

mod flow;
mod handler;
mod machine;
mod mnemonic;
pub mod names;
mod operand;
mod operations;
mod patterns;
pub mod registers;
mod simplify;
mod state;

use crate::extract::Image;

pub use machine::*;
pub use mnemonic::Mnemonic;
pub use operand::{Index, Operand};

pub fn lift(image: Image) -> Machine {
    let simplified = image
        .handlers
        .iter()
        .map(|source| simplify::simplify(source.body.clone()))
        .collect();
    let bodies = state::drop_unread_updates(simplified);

    let handlers = image
        .handlers
        .iter()
        .zip(&bodies)
        .map(|(source, body)| handler::lift(source, body))
        .collect();
    Machine { image, handlers }
}
