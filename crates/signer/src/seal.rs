//! The envelope `X-Gnarly`, `X-Dynosaur` and the device report travel in: enciphered under a random key that is hidden in the result.

use crate::base64::{self, BOGUS_ALPHABET, SEAL_ALPHABET};
use crate::lzw;
use crate::runtime::Runtime;

const HEADER: u8 = 0x4b;
const PACKED_HEADER: u8 = 0x4c;
const STATE_PREFIX: [u32; 4] = [0x4756_02b6, 0x23d2_2697, 0xe646_0233, 0x5687_0716];

/// Seals the fields of a signature.
pub fn seal(plain: &[u8], runtime: &mut impl Runtime) -> String {
    base64::encode(&envelope(HEADER, plain, runtime), SEAL_ALPHABET)
}

/// Seals a device report, which is packed first.
pub fn seal_report(report: &[u8], runtime: &mut impl Runtime) -> String {
    let packed = lzw::compress(report);
    base64::encode(&envelope(PACKED_HEADER, &packed, runtime), BOGUS_ALPHABET)
}

fn envelope(header: u8, plain: &[u8], runtime: &mut impl Runtime) -> Vec<u8> {
    let key = runtime.random_key();
    let key_bytes: Vec<u8> = key.iter().flat_map(|word| word.to_le_bytes()).collect();

    let mut sealed = encipher(plain, &key);
    let key_position = (sum(&key_bytes) + sum(&sealed)) % (sealed.len() + 1);
    sealed.splice(key_position..key_position, key_bytes);
    sealed.insert(0, header);

    sealed
}

fn sum(bytes: &[u8]) -> usize {
    bytes.iter().map(|byte| usize::from(*byte)).sum()
}

/// ChaCha with other constants, a key-dependent number of rounds, and two diagonals that are not ChaCha's.
fn encipher(plain: &[u8], key: &[u32; 12]) -> Vec<u8> {
    let rounds = (key.iter().map(|word| word & 15).sum::<u32>() & 15) + 5;

    let mut state = [0; 16];
    state[..4].copy_from_slice(&STATE_PREFIX);
    state[4..].copy_from_slice(key);

    let mut sealed = Vec::with_capacity(plain.len());
    for chunk in plain.chunks(64) {
        let stream = key_stream(&state, rounds);
        sealed.extend(chunk.iter().zip(stream).map(|(byte, key)| byte ^ key));
        state[12] = state[12].wrapping_add(1);
    }

    sealed
}

fn key_stream(state: &[u32; 16], rounds: u32) -> impl Iterator<Item = u8> {
    const COLUMNS: [[usize; 4]; 4] = [[0, 4, 8, 12], [1, 5, 9, 13], [2, 6, 10, 14], [3, 7, 11, 15]];
    const DIAGONALS: [[usize; 4]; 4] = [
        [0, 5, 10, 15],
        [1, 6, 11, 12],
        [2, 7, 12, 13],
        [3, 4, 13, 14],
    ];

    let mut mixed = *state;
    for round in 0..rounds {
        let lines = if round % 2 == 0 { COLUMNS } else { DIAGONALS };
        for line in lines {
            quarter_round(&mut mixed, line);
        }
    }

    mixed
        .into_iter()
        .zip(*state)
        .flat_map(|(mixed, start)| mixed.wrapping_add(start).to_le_bytes())
}

fn quarter_round(state: &mut [u32; 16], [a, b, c, d]: [usize; 4]) {
    for (target, source, rotated, bits) in
        [(a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)]
    {
        state[target] = state[target].wrapping_add(state[source]);
        state[rotated] = (state[rotated] ^ state[target]).rotate_left(bits);
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Captured {
        key: [u32; 12],
        report: String,
        sealed: String,
    }

    struct Key([u32; 12]);

    impl Runtime for Key {
        fn unix_milliseconds(&mut self) -> u64 {
            0
        }

        fn random(&mut self) -> u32 {
            0
        }

        fn random_key(&mut self) -> [u32; 12] {
            self.0
        }
    }

    /// Real browsers sent these.
    #[test]
    #[ignore = "needs samples/"]
    fn seals_reports_as_the_original_script() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../samples/captured/reports.json"
        );
        let reports: Vec<Captured> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

        for Captured {
            key,
            report,
            sealed,
        } in reports
        {
            assert_eq!(seal_report(report.as_bytes(), &mut Key(key)), sealed);
        }
    }
}
