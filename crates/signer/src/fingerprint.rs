//! The codes the scripts reduce a device and its use to.

use crate::device::{Device, EnvironmentChecks};
use crate::state::Interaction;

/// What the scripts make of a device.
#[derive(Clone, Copy)]
pub struct Fingerprint {
    pub environment_code: u32,
    pub canvas_hash: u32,
    /// The scripts then sign on, but wrongly.
    pub is_outside_browser: bool,
}

impl Fingerprint {
    pub fn of(device: &Device) -> Self {
        Self {
            environment_code: environment_code(&device.checks),
            canvas_hash: canvas_hash(&device.canvas.signature_drawing),
            is_outside_browser: device.checks.node,
        }
    }
}

/// Ties a signature's timestamp to the page's seed.
pub fn time_code(unix_seconds: u32, seed: u32, environment_code: u32) -> u32 {
    let mixed = unix_seconds ^ seed;
    (mixed >> 16) ^ (mixed & 0xffff) | environment_code << 16
}

/// What the scripts put in its place, without letting on, when they run outside a browser.
pub fn trap_time_code(environment_code: u32) -> u32 {
    environment_code << 16
}

/// Hashes 32 characters, each chosen by the hash so far.
pub fn canvas_hash(canvas: &str) -> u32 {
    let canvas = canvas.as_bytes();
    if canvas.is_empty() {
        return 0;
    }

    (0..32).fold(0xdead_beef, |hash: u32, _| {
        let character = canvas[hash as usize % canvas.len()];
        hash.wrapping_mul(65599).wrapping_add(character.into())
    })
}

/// Bit 0 says the checks ran. The scripts leave bits 8 and 11 unused.
pub fn environment_code(checks: &EnvironmentChecks) -> u32 {
    pack([
        (0, true),
        (1, checks.hooked),
        (2, checks.incognito),
        (3, checks.webdriver),
        (4, checks.phantom),
        (5, checks.node),
        (6, checks.debugger),
        (7, checks.foreign_dom),
        (9, checks.local_page),
        (10, checks.inconsistent),
        (12, checks.undetected_driver),
    ])
}

/// Says what is missing or suspicious; zero is a page used by hand.
pub fn interaction_code(seen: Interaction) -> u32 {
    pack([
        (1, !seen.moved),
        (2, !seen.clicked),
        (3, !seen.typed),
        (4, seen.moved && seen.moved_fast),
        (5, seen.typed && seen.typed_fast),
        (6, seen.impossible_touch),
        (7, seen.untrusted),
    ])
}

pub fn pack<const N: usize>(bits: [(u32, bool); N]) -> u32 {
    bits.into_iter()
        .fold(0, |code, (bit, set)| code | u32::from(set) << bit)
}
