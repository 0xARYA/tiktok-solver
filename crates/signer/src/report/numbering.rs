//! How the extra script writes its report: numbers for names, masked values, and everything shuffled.

use serde_json::{Map, Value};

use crate::base64::{self, SEAL_ALPHABET};
use crate::build::{Field, Numbering};
use crate::json::{Json, number, value};
use crate::shuffle::shuffle;

/// `[[1, "s", "masked"], [2, "o", [[…]]], …, ["i", end]]`: each entry a number, a type and a value.
pub fn encode(report: &Map<String, Value>, numbering: &Numbering, seed: u32, end: u32) -> String {
    let encoder = Encoder {
        salt: numbering.salt,
        mask: Mask::of(seed),
        seed,
    };

    let mut entries = encoder.entries(report, &numbering.fields);
    entries.push(value(&("i", end)));
    value(&entries).get().into()
}

struct Encoder {
    salt: u32,
    mask: Mask,
    seed: u32,
}

impl Encoder {
    /// An object's members in the order of their numbers, then shuffled. Those without a number are left out.
    fn entries(&self, object: &Map<String, Value>, fields: &[Field]) -> Vec<Json> {
        let mut numbered: Vec<(u32, Json)> = object
            .iter()
            .filter_map(|(name, member)| {
                let field = self.field(name, fields)?;
                Some((field.number, self.entry(member, field)))
            })
            .collect();
        numbered.sort_by_key(|(number, _)| *number);
        shuffle(&mut numbered, self.seed);

        numbered.into_iter().map(|(_, entry)| entry).collect()
    }

    fn field<'f>(&self, name: &str, fields: &'f [Field]) -> Option<&'f Field> {
        let find = |hash| fields.iter().find(|field| field.name_hash == hash);
        find(Some(hash_name(name, self.salt))).or_else(|| find(None))
    }

    fn entry(&self, member: &Value, field: &Field) -> Json {
        let number = field.number;
        match member {
            Value::Object(object) => value(&(number, "o", self.entries(object, &field.fields))),
            Value::Array(items) => {
                let items: Vec<Json> = items.iter().map(|item| self.mask(item)).collect();
                value(&(number, "a", items))
            }
            Value::String(_) => value(&(number, "s", self.mask(member))),
            Value::Number(_) => match as_integer(member) {
                Some(integer) => value(&(number, "i", self.mask.number(integer) ^ number)),
                None => value(&(number, "f", self.mask(member))),
            },
            Value::Bool(answer) => value(&(number, "i", answer)),
            Value::Null => value(&(number, "o", ())),
        }
    }

    fn mask(&self, item: &Value) -> Json {
        match item {
            Value::String(text) => value(&self.mask.text(text)),
            Value::Number(fraction) => match as_integer(item) {
                Some(integer) => value(&self.mask.number(integer)),
                None => number(fraction.as_f64().unwrap_or_default()),
            },
            _ => value(item),
        }
    }
}

/// An integer cut down to 32 bits. Floats too large for a fraction count as integers.
fn as_integer(value: &Value) -> Option<u32> {
    let float = || value.as_f64().filter(|float| float.fract() == 0.0);
    match value.as_i64() {
        Some(integer) => Some(integer as u32),
        None => float().map(to_u32),
    }
}

/// Flips the same bits of every byte, then rotates it.
struct Mask {
    bits: u8,
    rotation: u32,
}

impl Mask {
    fn of(seed: u32) -> Self {
        Self {
            bits: 165 ^ seed as u8,
            rotation: (seed >> 3) % 7 + 1,
        }
    }

    fn byte(&self, byte: u8) -> u8 {
        (byte ^ self.bits).rotate_left(self.rotation)
    }

    fn number(&self, number: u32) -> u32 {
        u32::from_le_bytes(number.to_le_bytes().map(|byte| self.byte(byte)))
    }

    fn text(&self, text: &str) -> String {
        let units = text.encode_utf16();
        let bytes: Vec<u8> = units.map(|unit| self.byte(unit as u8)).collect();
        base64::encode(&bytes, SEAL_ALPHABET)
    }
}

/// FNV-1a and a weighted sum in JavaScript's numbers, whose products lose the bits that do not fit a float.
fn hash_name(name: &str, salt: u32) -> u32 {
    const PRIME: f64 = 16_777_619.0;

    let units = || name.encode_utf16().map(u32::from);
    let hash = units().fold(0x811c_9dc5_u32, |hash, unit| {
        to_u32(PRIME * f64::from((hash ^ unit) as i32))
    });
    let sum: u32 = (1..).zip(units()).map(|(place, unit)| place * unit).sum();

    salt ^ hash ^ to_u32(PRIME * f64::from(sum))
}

/// JavaScript's `>>> 0`.
fn to_u32(number: f64) -> u32 {
    number.rem_euclid(4_294_967_296.0) as u32
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Captured {
        report: Map<String, Value>,
        numbering: Numbering,
        seed: u32,
        end: u32,
        data: String,
    }

    #[test]
    fn hashes_names_as_the_original_script() {
        assert_eq!(hash_name("navigator", 0x3dbc_8110), 0x55f8_cb11);
        assert_eq!(hash_name("wID", 0x3dbc_8110), 0xce9d_e3bb);
    }

    /// A real browser sent this.
    #[test]
    #[ignore = "needs samples/"]
    fn encodes_as_the_original_script() {
        let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");
        let captured = std::fs::read_to_string(format!("{samples}/captured/extra-report.json"));
        let captured: Captured = serde_json::from_str(&captured.unwrap()).unwrap();

        let encoded = encode(
            &captured.report,
            &captured.numbering,
            captured.seed,
            captured.end,
        );
        assert_eq!(encoded, captured.data);
    }
}
