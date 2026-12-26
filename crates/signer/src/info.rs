//! `X-Mssdk-Info`: the device's own description and the time, under XXTEA with a key sent in front.

use crate::base64::{self, URL_ALPHABET};
use crate::runtime::Runtime;

const LETTERS: &[u8; 62] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// `info` is a JSON object with at least one member.
pub fn seal(info: &str, runtime: &mut impl Runtime) -> String {
    let now = runtime.unix_milliseconds();
    let key: [u8; 4] = std::array::from_fn(|_| LETTERS[usize::from(runtime.random_below(62))]);

    let members = info.strip_suffix('}').unwrap_or(info);
    let plain = format!("{members},\"timestamp\":{now}}}");
    let sealed = encipher(plain.as_bytes(), u32::from_le_bytes(key));

    String::from_iter(key.map(char::from)) + &base64::encode(&sealed, URL_ALPHABET)
}

/// XXTEA with a one-word key, over the text and its length.
fn encipher(plain: &[u8], key: u32) -> Vec<u8> {
    let mut words: Vec<u32> = plain
        .chunks(4)
        .map(|chunk| {
            let bytes = std::array::from_fn(|index| chunk.get(index).copied().unwrap_or(0));
            u32::from_le_bytes(bytes)
        })
        .collect();
    words.push(plain.len() as u32);

    let count = words.len();
    let mut sum = 0_u32;
    let mut previous = words[count - 1];
    for _ in 0..6 + 52 / count {
        sum = sum.wrapping_add(0x9e37_79b9);

        for position in 0..count {
            let next = words[(position + 1) % count];
            let uses_key = position as u32 & 3 == sum >> 2 & 3;
            let key = if uses_key { key } else { 0 };

            let shifted = (previous >> 5 ^ next << 2).wrapping_add(next >> 3 ^ previous << 4);
            let mixed = shifted ^ (sum ^ next).wrapping_add(key ^ previous);

            words[position] = words[position].wrapping_add(mixed);
            previous = words[position];
        }
    }

    words.into_iter().flat_map(u32::to_le_bytes).collect()
}
