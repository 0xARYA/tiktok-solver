//! SDK 5.0: a computed `X-Bogus`, then `_signature`, which packs hashes of the page, the device and the
//! request bit by bit.

mod body;

use std::cmp::Ordering;
use std::collections::HashMap;

use body::Body;

use crate::base64::{self, URL_ALPHABET};
use crate::bogus::Bogus;
use crate::device::{Device, EnvironmentChecks};
use crate::fingerprint::{Fingerprint, environment_code, pack};
use crate::request::Request;
use crate::runtime::Runtime;
use crate::state::PageState;
use crate::url;

const PREFIX: &str = "_02B4Z6wo00001";
/// Stands above the 32 bits that say when and where the page signed.
const MARK: u32 = 0b10_0000_0011_0000;
const FRONTEND_VERSION: u32 = 2;
const MODULUS: u32 = 65521;

pub struct Legacy {
    bogus: Bogus,
    user_agent: String,
    canvas_hash: u32,
    checks: EnvironmentChecks,
    is_recent_chrome: bool,
}

impl Legacy {
    pub fn new(device: &Device, fingerprint: Fingerprint) -> Self {
        Self {
            bogus: Bogus::new(device, fingerprint),
            user_agent: device.user_agent.clone(),
            canvas_hash: fingerprint.canvas_hash,
            checks: device.checks,
            is_recent_chrome: is_recent_chrome(&device.user_agent),
        }
    }

    /// The URL with both parameters.
    pub fn sign(
        &self,
        state: &PageState,
        url: &str,
        request: &Request,
        runtime: &mut impl Runtime,
    ) -> String {
        // The environment checks run for `_signature`, which comes after `X-Bogus`.
        let environment_code = self.environment_code(checks_run(state) - 1);
        let query = url::query(url);
        let bogus = self
            .bogus
            .sign(environment_code, state, query, request.body, runtime);
        let url = url::append(url, "X-Bogus", &bogus);

        match Body::of(request.content_type, request.body) {
            Body::Unsigned => url,

            body => {
                let signature = self.signature(state, &url, &body, runtime);
                url::append(&url, "_signature", &signature)
            }
        }
    }

    pub fn frontier_environment_code(&self, state: &PageState) -> u32 {
        self.environment_code(checks_run(state))
    }

    /// Nothing before the checks have run.
    fn environment_code(&self, checks_run: u32) -> u32 {
        if checks_run == 0 {
            0
        } else {
            environment_code(&self.checks_after(checks_run))
        }
    }

    /// From the second time on they mistake every browser but a recent Chrome for one with a debugger open.
    fn checks_after(&self, checks_run: u32) -> EnvironmentChecks {
        let is_mistaken = checks_run > 1 && !self.is_recent_chrome;

        EnvironmentChecks {
            debugger: self.checks.debugger || is_mistaken,
            ..self.checks
        }
    }

    fn signature(
        &self,
        state: &PageState,
        url: &str,
        body: &Body,
        runtime: &mut impl Runtime,
    ) -> String {
        let now = runtime.unix_seconds();
        let page_hash = hash(hash(0, &now.to_string()), &state.location) % MODULUS;
        let moment = now ^ page_hash.wrapping_mul(MODULUS);

        let marked_moment = u64::from(MARK) << 32 | u64::from(moment);
        let seed = hash(0, &marked_moment.to_string());
        let agent_hash = hash(seed, &self.user_agent) % MODULUS;
        let request_hash = hash(seed, &describe(url, body)) % MODULUS;

        let checks = self.checks_after(checks_run(state));
        let checks_and_version = checks_code(&checks) << 8 | FRONTEND_VERSION << 4;

        let signature = [
            PREFIX.to_string(),
            spell(&[moment, MARK, self.canvas_hash ^ moment]),
            spell(&[agent_hash << 16 | request_hash, checks_and_version ^ moment]),
            spell(&[page_hash << 2]),
        ]
        .concat();
        let checksum = code_point_hash(&signature) & 0xff;

        format!("{signature}{checksum:02x}")
    }
}

/// Once for every signature that takes in what they find.
fn checks_run(state: &PageState) -> u32 {
    state.signed_requests + state.frontier_signatures
}

fn is_recent_chrome(user_agent: &str) -> bool {
    let user_agent = user_agent.to_lowercase();
    let major_version = user_agent
        .split_once("chrome/")
        .and_then(|(_, version)| version.split('.').next()?.parse::<u32>().ok());

    major_version.is_some_and(|version| version >= 91)
}

/// Six bits to a character. Bits that do not fill one are lost.
fn spell(words: &[u32]) -> String {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
    let mut text = base64::encode(&bytes, URL_ALPHABET);
    text.truncate(bytes.len() * 8 / 6);

    text
}

/// `body_hash=…&aid=1988&…&pathname=/api/&tt_webid=&uuid=`
fn describe(url: &str, body: &Body) -> String {
    let body_hash = body
        .text()
        .map(|text| format!("body_hash={}&", code_point_hash(&text)))
        .unwrap_or_default();
    let parameters: String = sorted_parameters(url::query(url))
        .iter()
        .map(|(name, value)| format!("{name}={value}&"))
        .collect();
    let path = url::path(url);

    format!("{body_hash}{parameters}pathname={path}&tt_webid=&uuid=")
}

/// Every name once, with the last value it is given.
fn sorted_parameters(query: &str) -> Vec<(&str, &str)> {
    // The scripts miss a query that does not start with a plain name and a value.
    let first_name = query.split_once('=').map_or("", |(name, _)| name);
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    if first_name.is_empty() || !first_name.bytes().all(is_word) {
        return Vec::new();
    }

    let last_values: HashMap<&str, &str> = parameters(query).collect();
    let mut sorted: Vec<_> = last_values.into_iter().collect();
    sorted.sort_by(|(left, _), (right, _)| compare(left, right));

    sorted
}

/// Names and values of a query. A value ends at a second `=`.
fn parameters(query: &str) -> impl Iterator<Item = (&str, &str)> {
    query.split('&').map(|parameter| {
        let mut parts = parameter.split('=');
        let name = parts.next().unwrap_or_default();
        let value = parts.next().unwrap_or("undefined");
        (name, value)
    })
}

/// The order of JavaScript's `sort`.
fn compare(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

fn hash(seed: u32, text: &str) -> u32 {
    text.encode_utf16().fold(seed, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(65599)
    })
}

fn code_point_hash(text: &str) -> u32 {
    text.chars().fold(0_u32, |hash, character| {
        hash.wrapping_mul(65599).wrapping_add(character.into())
    })
}

/// Bit 0 says the checks ran, bit 12 would say the page called the signer itself.
fn checks_code(checks: &EnvironmentChecks) -> u32 {
    pack([
        (0, true),
        (1, checks.undetected_driver),
        (2, checks.hooked),
        (3, checks.incognito),
        (4, checks.webdriver),
        (5, checks.phantom),
        (6, checks.node),
        (7, checks.debugger),
        (8, checks.foreign_dom),
        (10, checks.local_page),
        (11, checks.inconsistent),
    ])
}
