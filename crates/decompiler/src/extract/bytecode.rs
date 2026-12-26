use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use flate2::read::DeflateDecoder;
use oxc::ast::ast::*;

use crate::error::{Error, Result};

/// Decodes the bytecode initializer: `decode("<base64>")`, optionally wrapped in a raw inflate call.
pub fn decode(initializer: &Expression) -> Result<Vec<u8>> {
    let Expression::CallExpression(outer) = initializer else {
        return Err(Error::Envelope("initializer is not a call".into()));
    };

    match outer.arguments.as_slice() {
        [Argument::StringLiteral(literal)] => base64(literal),
        [Argument::CallExpression(inner)] => match inner.arguments.as_slice() {
            [Argument::StringLiteral(literal)] => inflate(&base64(literal)?),
            _ => Err(Error::Envelope(
                "inner call does not take one string".into(),
            )),
        },
        _ => Err(Error::Envelope("unrecognized call shape".into())),
    }
}

fn base64(literal: &StringLiteral) -> Result<Vec<u8>> {
    let text = literal
        .value
        .as_str()
        .ok_or_else(|| Error::Envelope("literal is not valid text".into()))?;
    STANDARD
        .decode(text)
        .map_err(|error| Error::Envelope(error.to_string()))
}

fn inflate(deflated: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    DeflateDecoder::new(deflated)
        .read_to_end(&mut bytes)
        .map_err(|error| Error::Envelope(error.to_string()))?;
    Ok(bytes)
}
