//! The scripts' LZW: codes start at eight bits, grow with the table, and fill bytes from the lowest bit up.

use std::collections::HashMap;

const FIRST_CODE: usize = 256;
const FIRST_WIDTH: u32 = 8;

pub fn compress(plain: &[u8]) -> Vec<u8> {
    let mut packed = Vec::new();
    let Some((first, rest)) = plain.split_first() else {
        return packed;
    };

    let mut codes = HashMap::new();
    let mut width = FIRST_WIDTH;
    let mut pending: u64 = 0;
    let mut pending_bits = 0;
    let mut write = |code: usize, width: u32| {
        pending |= (code as u64) << pending_bits;
        pending_bits += width;
        while pending_bits >= 8 {
            packed.push(pending as u8);
            pending >>= 8;
            pending_bits -= 8;
        }
    };

    let mut code = usize::from(*first);
    for byte in rest {
        if let Some(longer) = codes.get(&(code, *byte)) {
            code = *longer;
            continue;
        }

        write(code, width);
        let next_code = FIRST_CODE + codes.len();
        if next_code.is_power_of_two() {
            width += 1;
        }
        codes.insert((code, *byte), next_code);
        code = usize::from(*byte);
    }
    write(code, width);
    // Whatever does not fill a byte still takes one.
    write(0, 7);

    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by the scripts' own function.
    #[test]
    fn packs_as_the_original_script() {
        let plain = b"abababababcabcabcabcaaaaaaa";
        let packed = [
            97, 98, 0, 10, 12, 40, 102, 12, 64, 131, 5, 15, 134, 89, 200, 48, 12,
        ];

        assert_eq!(compress(plain), packed);
    }
}
