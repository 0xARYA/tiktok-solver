use md5::{Digest, Md5};

pub fn md5(data: &[u8]) -> [u8; 16] {
    Md5::digest(data).into()
}

pub fn md5_hex(data: &[u8]) -> String {
    hex(&md5(data))
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";

    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|nibble| char::from(DIGITS[usize::from(nibble)]))
        .collect()
}

/// FNV-1a from another start and with an extra `hash += hash << 5` after every byte.
pub fn fnv(data: &[u8]) -> [u8; 4] {
    let hash = data.iter().fold(0x811c_9dc4_u32, |hash, byte| {
        let mixed = (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
        mixed.wrapping_add(mixed << 5)
    });
    hash.to_be_bytes()
}
