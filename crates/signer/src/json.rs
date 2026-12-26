//! JSON as the scripts write it: members in the order given, numbers as JavaScript prints them.

use serde::Serialize;
use serde_json::value::{RawValue, to_raw_value};

pub type Json = Box<RawValue>;

/// `object! { "name": value, … }`
macro_rules! object {
    ($($name:literal: $value:expr),* $(,)?) => {
        $crate::json::members(&[$(($name, $crate::json::value(&$value))),*])
    };
}
pub(crate) use object;

pub fn value(value: &impl Serialize) -> Json {
    to_raw_value(value).expect("nothing here fails to serialize")
}

pub fn number(number: f64) -> Json {
    raw(ryu_js::Buffer::new().format(number).into())
}

pub fn members(members: &[(&str, Json)]) -> Json {
    let members: Vec<String> = members
        .iter()
        .map(|(name, value)| format!("\"{name}\":{value}"))
        .collect();
    raw(format!("{{{}}}", members.join(",")))
}

fn raw(json: String) -> Json {
    RawValue::from_string(json).expect("the text is JSON")
}
