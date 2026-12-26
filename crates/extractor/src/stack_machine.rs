//! Reads releases of SDK 5.0 and 5.1, whose program runs on a stack machine rather than on registers.
//! All there is to read are the program's strings, which come packed with it.

use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use flate2::read::DeflateDecoder;
use signer::{Build, Signing};

use crate::error::{Error, Result};
use crate::versions;

/// How the packed program starts: a quote, then base64 of `PK\x02\x00`.
const START: &str = "\"UEsCA";
/// Only SDK 5.0 sends this parameter.
const LEGACY_PARAMETER: &str = "_signature";
const DAMAGED: Error = Error::NotFound("readable stack machine program");

/// Nothing for a script without a stack machine.
pub fn read(main: &str) -> Result<Option<Build>> {
    let Some(start) = main.find(START) else {
        return Ok(None);
    };

    let packed = main[start..].split('"').nth(1).unwrap_or_default();
    let strings = strings(packed)?;
    let is_legacy = strings.iter().any(|string| string == LEGACY_PARAMETER);

    Ok(Some(Build {
        sdk_version: versions::first_of_length(&strings, 3).ok_or(versions::NO_SDK)?,
        scm_version: versions::first_of_length(&strings, 4).ok_or(versions::NO_SCM)?,
        signing: if is_legacy {
            Signing::Legacy
        } else {
            Signing::EarlyGnarly
        },
    }))
}

/// The unpacked program begins with a count and so many strings.
fn strings(packed: &str) -> Result<Vec<String>> {
    let packed = STANDARD.decode(packed).map_err(|_| DAMAGED)?;
    let mut program = Vec::new();
    DeflateDecoder::new(&*unmask(&packed)?)
        .read_to_end(&mut program)
        .map_err(|_| DAMAGED)?;

    let (count, mut rest) = read_number(&program).ok_or(DAMAGED)?;
    let mut strings = Vec::new();
    for _ in 0..count {
        // They are UTF-8, and end with a byte UTF-8 has no use for.
        let end = rest.iter().position(|byte| *byte >= 0xf8).ok_or(DAMAGED)?;
        let string = String::from_utf8(rest[..end].to_vec()).map_err(|_| DAMAGED)?;
        strings.push(string);
        rest = &rest[end + 1..];
    }

    Ok(strings)
}

/// Four bytes that say what it is, four that sum up to the key, then the content under a running XOR.
fn unmask(packed: &[u8]) -> Result<Vec<u8>> {
    let (header, content) = packed.split_at_checked(8).ok_or(DAMAGED)?;
    let sum: usize = header[4..].iter().map(|byte| usize::from(*byte)).sum();
    let key = sum % 256;

    let masks = (0..).map(|index| (key + key % 10 * index) as u8);
    Ok(content
        .iter()
        .zip(masks)
        .map(|(byte, mask)| byte ^ mask)
        .collect())
}

/// A number in LEB128, and what follows it.
fn read_number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let length = bytes.iter().position(|byte| byte & 0x80 == 0)? + 1;
    let (digits, rest) = bytes.split_at(length);
    let number = digits
        .iter()
        .rev()
        .fold(0, |number, digit| number << 7 | usize::from(digit & 0x7f));

    Some((number, rest))
}
