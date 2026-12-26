//! `X-Gnarly`: numbered fields and their checksums, shuffled by the page's seed.

use crate::build::Build;
use crate::device::Device;
use crate::digest::md5_hex;
use crate::fingerprint::{Fingerprint, interaction_code, time_code, trap_time_code};
use crate::runtime::Runtime;
use crate::seal::seal;
use crate::state::PageState;

/// The time the scripts pretend it is when they find themselves outside a browser.
const TRAP_TIME: u32 = 0x6955_b900;

/// Which of its fields a release sends.
#[derive(PartialEq, Eq)]
pub enum Version {
    /// SDK 5.1.
    Early,
    /// SDK 5.2 adds the release and the page's request counts.
    Counting,
    /// SDK 5.3 adds a code of the page.
    WithPageCode,
}

pub struct Gnarly {
    sdk_version: String,
    scm_version: String,
    version: Version,
    fingerprint: Fingerprint,
    agent_digest: String,
}

impl Gnarly {
    pub fn new(build: &Build, version: Version, device: &Device, fingerprint: Fingerprint) -> Self {
        Self {
            sdk_version: build.sdk_version.clone(),
            scm_version: build.scm_version.clone(),
            version,
            fingerprint,
            agent_digest: md5_hex(device.user_agent.as_bytes()),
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
        let query_digest = md5_hex(query.as_bytes());
        let body_digest = md5_hex(body);
        let values = self.values(state, now, &query_digest, &body_digest);

        let mut fields: Vec<(u8, Value)> = (0..).zip(values).collect();
        // SDK 5.1 shuffles too, but then collects the fields in an object, which puts them back in order.
        if self.version != Version::Early {
            shuffle(&mut fields, state.gnarly_seed);
        }

        seal(&serialize(&fields), runtime)
    }

    /// The fields in the order of their numbers. The first is a checksum over the rest.
    fn values<'a>(
        &'a self,
        state: &PageState,
        now: u32,
        query_digest: &'a str,
        body_digest: &'a str,
    ) -> Vec<Value<'a>> {
        use Value::{Number, Text};

        let seed = state.gnarly_seed;
        let mut values = vec![
            Number(0),
            Number(self.fingerprint.environment_code),
            Number(interaction_code(state.interaction)),
            Text(query_digest),
            Text(body_digest),
            Text(&self.agent_digest),
            Number(now),
            Number(self.fingerprint.canvas_hash),
            Number(seed),
            Text(&self.sdk_version),
        ];

        if self.version != Version::Early {
            values.extend([
                Text(&self.scm_version),
                Number(1),
                Number(state.total_requests),
                Number(state.signed_requests),
                Number(self.time_code(now, seed)),
            ]);
            if self.version == Version::WithPageCode {
                values.push(Number(self.page_code(now, seed)));
            }
            values.push(Number(checksum(&values, leading_bytes)));
        }

        values[0] = Number(checksum(&values, as_number));

        values
    }

    /// SDK 5.3 has the trap in the page code instead.
    fn time_code(&self, now: u32, seed: u32) -> u32 {
        if self.fingerprint.is_outside_browser && self.version == Version::Counting {
            trap_time_code(self.fingerprint.environment_code)
        } else {
            time_code(now, seed, self.fingerprint.environment_code)
        }
    }

    fn page_code(&self, now: u32, seed: u32) -> u32 {
        let now = if self.fingerprint.is_outside_browser {
            TRAP_TIME
        } else {
            now
        };

        (now & 0xffff | self.fingerprint.canvas_hash << 16) ^ seed
    }
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Number(u32),
    Text(&'a str),
}

fn checksum(values: &[Value], number_of_text: fn(&str) -> u32) -> u32 {
    values.iter().fold(0, |sum, value| {
        sum ^ match value {
            Value::Number(number) => *number,
            Value::Text(text) => number_of_text(text),
        }
    })
}

fn leading_bytes(text: &str) -> u32 {
    text.bytes()
        .take(4)
        .fold(0, |number, byte| number << 8 | u32::from(byte))
}

/// What JavaScript's `^` makes of a string: nothing, unless a digest happens to spell a finite number.
fn as_number(text: &str) -> u32 {
    let number = text.parse::<f64>().unwrap_or_default();
    (number % 4_294_967_296.0) as u32
}

fn shuffle(fields: &mut [(u8, Value)], seed: u32) {
    let mut state = seed;
    for last in (1..fields.len()).rev() {
        state = state.wrapping_mul(1_664_525).wrapping_add(0x3c6e_f35f);
        let chosen = (u64::from(state) * (last as u64 + 1)) >> 32;
        fields.swap(chosen as usize, last);
    }
}

fn serialize(fields: &[(u8, Value)]) -> Vec<u8> {
    let mut bytes = vec![fields.len() as u8];
    let mut push = |tag: u8, value: &[u8]| {
        bytes.push(tag);
        bytes.extend((value.len() as u16).to_be_bytes());
        bytes.extend(value);
    };

    for (tag, value) in fields {
        match value {
            Value::Number(number) => match u16::try_from(*number) {
                Ok(short) => push(*tag, &short.to_be_bytes()),
                Err(_) => push(*tag, &number.to_be_bytes()),
            },
            Value::Text(text) => push(*tag, text.as_bytes()),
        }
    }

    bytes
}
