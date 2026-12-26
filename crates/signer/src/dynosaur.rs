//! `X-Dynosaur`: scrambled fields in a fixed order, the first of them a checksum over the rest.

use crate::build::{Build, ExtraScript, Step};
use crate::device::Device;
use crate::digest::fnv;
use crate::fingerprint::{Fingerprint, interaction_code, time_code, trap_time_code};
use crate::proof;
use crate::runtime::Runtime;
use crate::seal::seal;
use crate::state::PageState;

const FIRST_TAG: u8 = 32;

/// Holds the places of the checksum and of two fields the scripts never fill.
const PLACEHOLDER: [u8; 6] = [94, 222, 223, 224, 0, 1];

pub struct Dynosaur {
    fingerprint: Fingerprint,
    proof: Vec<Step>,
    fixed: FixedFields,
}

impl Dynosaur {
    pub fn new(
        build: &Build,
        extra: &ExtraScript,
        device: &Device,
        fingerprint: Fingerprint,
    ) -> Self {
        Self {
            fingerprint,
            proof: extra.proof.clone(),
            fixed: FixedFields {
                zero: scramble("0"),
                environment_code: scramble(fingerprint.environment_code),
                sdk_version: scramble(&build.sdk_version),
                canvas_hash: scramble(fingerprint.canvas_hash),
                user_agent: fnv(device.user_agent.as_bytes()),
                scm_version: scramble(&build.scm_version),
                extra_scm_version: scramble(&extra.scm_version),
                extra_seed: scramble(proof::seed_digest(extra)),
                server_proof: fnv(extra.server_proof.as_bytes()),
            },
        }
    }

    pub fn sign(
        &self,
        state: &PageState,
        query: &str,
        body: &[u8],
        runtime: &mut impl Runtime,
    ) -> String {
        let now = runtime.unix_seconds();
        let seed = state.dynosaur_seed;
        let location: String = state.location.chars().take(50).collect();

        let fixed = &self.fixed;
        let mut fields: [&[u8]; 25] = [
            &PLACEHOLDER,
            &PLACEHOLDER,
            &PLACEHOLDER,
            &fixed.zero,
            &scramble(self.time_code(now, seed)),
            &scramble(state.signed_requests),
            &fixed.environment_code,
            &scramble(now),
            &scramble(proof::compute(&self.proof, seed)),
            &fixed.zero,
            &fixed.sdk_version,
            &fnv(body),
            &fixed.canvas_hash,
            &fixed.zero,
            &fnv(query.as_bytes()),
            &scramble(state.total_requests),
            &fixed.user_agent,
            &fixed.scm_version,
            &fixed.extra_scm_version,
            &fixed.extra_seed,
            &scramble(seed),
            &scramble(location),
            &scramble(interaction_code(state.interaction)),
            &fixed.zero,
            &fixed.server_proof,
        ];

        let checksum = fields.iter().fold(0, |sum, field| sum ^ field[1]);
        let checksum = scramble_checksum(checksum);
        fields[0] = &checksum;

        seal(&serialize(&fields), runtime)
    }

    fn time_code(&self, now: u32, seed: u32) -> u32 {
        if self.fingerprint.is_outside_browser {
            trap_time_code(self.fingerprint.environment_code)
        } else {
            time_code(now, seed, self.fingerprint.environment_code)
        }
    }
}

/// The fields that are the same in every signature of a device.
struct FixedFields {
    zero: Vec<u8>,
    environment_code: Vec<u8>,
    sdk_version: Vec<u8>,
    canvas_hash: Vec<u8>,
    user_agent: [u8; 4],
    scm_version: Vec<u8>,
    extra_scm_version: Vec<u8>,
    extra_seed: Vec<u8>,
    server_proof: [u8; 4],
}

fn scramble(value: impl ToString) -> Vec<u8> {
    scramble_with(&value.to_string(), |byte, index| {
        let masked = (byte ^ index.wrapping_add(103))
            .wrapping_add(1)
            .wrapping_add(index & 170);
        (masked.rotate_left(2) ^ 187).wrapping_add(1)
    })
}

fn scramble_checksum(checksum: u8) -> Vec<u8> {
    scramble_with(&checksum.to_string(), |byte, index| {
        let masked = (byte ^ index.wrapping_add(102)).wrapping_add(index & 170);
        (masked ^ 165).rotate_left(1) ^ 187
    })
}

/// The scrambled text, filled up to four bytes, then its length.
fn scramble_with(text: &str, scramble_byte: impl Fn(u8, u8) -> u8) -> Vec<u8> {
    const FILLER: u8 = 221;
    let scrambled = text
        .bytes()
        .zip(0_u8..=255)
        .map(|(byte, index)| scramble_byte(byte, index));

    let mut bytes = Vec::with_capacity(text.len() + 6);
    bytes.extend(scrambled);
    bytes.extend((text.len()..4).map(|index| FILLER + index as u8));
    bytes.extend((text.len() as u16).to_be_bytes());

    bytes
}

fn serialize(fields: &[&[u8]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(512);
    for (tag, field) in (FIRST_TAG..).zip(fields) {
        bytes.push(tag);
        bytes.extend((field.len() as u16).to_be_bytes());
        bytes.extend(*field);
    }

    bytes
}
