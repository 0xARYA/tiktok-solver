//! `X-Bogus`: a few bytes about the page and their parity, under RC4.

use rc4::{KeyInit, Rc4, StreamCipher};

use crate::base64::{self, BOGUS_ALPHABET, STANDARD_ALPHABET, URL_BOGUS_ALPHABET};
use crate::device::Device;
use crate::digest::md5;
use crate::fingerprint::{Fingerprint, interaction_code};
use crate::runtime::Runtime;
use crate::state::PageState;

/// Marks a signature of `frontierSign`, made by a script that has been set up.
const FRONTIER: u8 = 1 << 6 | 1 << 5;
const REQUEST: u8 = 2;
const REQUEST_KEY: u8 = 255;

pub struct Bogus {
    user_agent: Vec<u8>,
    canvas_hash: [u8; 4],
}

impl Bogus {
    pub fn new(device: &Device, fingerprint: Fingerprint) -> Self {
        Self {
            user_agent: device.user_agent.clone().into_bytes(),
            canvas_hash: fingerprint.canvas_hash.to_be_bytes(),
        }
    }

    /// What the SDKs before 5.3 append to the URL of a request.
    pub fn sign(
        &self,
        environment_code: u32,
        state: &PageState,
        query: &str,
        body: &[u8],
        runtime: &mut impl Runtime,
    ) -> String {
        let codes = page_codes(environment_code, state);

        let mut enciphered_agent = self.user_agent.clone();
        Rc4::new(&codes.into()).apply_keystream(&mut enciphered_agent);
        let agent = base64::encode(&enciphered_agent, STANDARD_ALPHABET);

        let fields = [
            &[64][..],
            &codes,
            &tail(md5(&md5(query.as_bytes()))),
            &tail(md5(&md5(body))),
            &tail(md5(agent.as_bytes())),
            &runtime.unix_seconds().to_be_bytes(),
            &self.canvas_hash,
        ];
        seal(REQUEST, REQUEST_KEY, &fields.concat(), URL_BOGUS_ALPHABET)
    }
}

/// What `frontierSign` gives for a payload.
pub fn sign_frontier(
    environment_code: u32,
    state: &PageState,
    payload_digest: &[u8; 16],
    runtime: &mut impl Runtime,
) -> String {
    let kind = FRONTIER | (runtime.random_below(100) & 1) << 4;
    let fields = [
        &[state.frontier_signatures as u8 & 63][..],
        &page_codes(environment_code, state),
        &tail(md5(&md5(&[]))),
        &tail(md5(payload_digest)),
        &[runtime.random_below(255)],
    ];
    seal(
        kind,
        runtime.random_below(255),
        &fields.concat(),
        BOGUS_ALPHABET,
    )
}

fn page_codes(environment_code: u32, state: &PageState) -> [u8; 3] {
    let [.., high, low] = environment_code.to_be_bytes();
    [high, low, interaction_code(state.interaction) as u8]
}

/// Of a digest only the last two bytes are kept.
fn tail([.., high, low]: [u8; 16]) -> [u8; 2] {
    [high, low]
}

fn seal(kind: u8, key: u8, fields: &[u8], alphabet: &[u8; 64]) -> String {
    let parity = fields.iter().fold(0, |parity, byte| parity ^ byte);
    let mut sealed = [fields, &[parity]].concat();
    Rc4::new(&[key].into()).apply_keystream(&mut sealed);

    base64::encode(&[&[kind, key], sealed.as_slice()].concat(), alphabet)
}
