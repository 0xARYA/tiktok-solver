//! The envelope `X-Gnarly` and `X-Dynosaur` travel in: enciphered under a random key that is hidden in the result.

use crate::base64::{self, SEAL_ALPHABET};
use crate::runtime::Runtime;

const HEADER: u8 = 0x4b;
const STATE_PREFIX: [u32; 4] = [0x4756_02b6, 0x23d2_2697, 0xe646_0233, 0x5687_0716];

pub fn seal(plain: &[u8], runtime: &mut impl Runtime) -> String {
    let key = runtime.random_key();
    let key_bytes: Vec<u8> = key.iter().flat_map(|word| word.to_le_bytes()).collect();

    let mut sealed = encipher(plain, &key);
    let sum: usize = key_bytes
        .iter()
        .chain(&sealed)
        .map(|byte| usize::from(*byte))
        .sum();
    let key_position = sum % (sealed.len() + 1);
    sealed.splice(key_position..key_position, key_bytes);
    sealed.insert(0, HEADER);

    base64::encode(&sealed, SEAL_ALPHABET)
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
