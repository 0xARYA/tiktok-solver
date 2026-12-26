use std::cmp::Ordering;

use serde_json::{Map, Value};

use super::{compare, parameters};
use crate::url;

/// A request's body as the scripts sign it.
pub enum Body {
    Nothing,
    Json(Value),
    Form(Map<String, Value>),
    /// Of any other type, or none: such a request gets no `_signature`.
    Unsigned,
}

impl Body {
    pub fn of(content_type: Option<&str>, body: &[u8]) -> Self {
        if body.is_empty() {
            return Self::Nothing;
        }

        let content_type = content_type.unwrap_or_default().to_lowercase();
        match content_type.split(';').next().unwrap_or_default() {
            "application/json" => serde_json::from_slice(body).map_or(Self::Unsigned, Self::Json),

            "application/x-www-form-urlencoded" => {
                let fields = parameters(&String::from_utf8_lossy(body))
                    .map(|(name, value)| (name.into(), url::decode(value).into()))
                    .collect();
                Self::Form(fields)
            }

            _ => Self::Unsigned,
        }
    }

    /// Nothing for a body the scripts take for empty.
    pub fn text(&self) -> Option<String> {
        match self {
            Self::Json(value) => {
                let is_empty = match value {
                    Value::Null | Value::Bool(false) => true,
                    Value::Number(number) => number.as_f64() == Some(0.0),
                    Value::String(text) => text.is_empty(),
                    Value::Object(members) => members.is_empty(),
                    _ => false,
                };
                (!is_empty).then(|| stringify(value))
            }

            Self::Form(fields) => Some(stringify_object(fields)),
            Self::Nothing | Self::Unsigned => None,
        }
    }
}

/// The scripts' own JSON: sorted members, and strings as they are, without escapes.
fn stringify(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),

        Value::Number(number) => {
            let number = number.as_f64().unwrap_or_default();
            ryu_js::Buffer::new().format(number).into()
        }

        Value::String(text) if text == "NaN" => "null".into(),
        Value::String(text) => format!("\"{text}\""),

        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(stringify).collect();
            format!("[{}]", items.join(","))
        }

        Value::Object(members) => stringify_object(members),
    }
}

fn stringify_object(members: &Map<String, Value>) -> String {
    let mut members: Vec<_> = members.iter().collect();
    members.sort_by(|(left, _), (right, _)| {
        let indices = (array_index(left), array_index(right));
        match indices {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => compare(left, right),
        }
    });

    let members: Vec<String> = members
        .into_iter()
        .map(|(name, value)| format!("\"{name}\":{}", stringify(value)))
        .collect();

    // The scripts drop trailing commas this way, which also changes strings that hold a `,}`.
    format!("{{{}}}", members.join(",")).replace(",}", "}")
}

/// JavaScript objects list these names before any other.
fn array_index(name: &str) -> Option<u32> {
    let index: u32 = name.parse().ok()?;
    (index != u32::MAX && index.to_string() == name).then_some(index)
}
