use crate::error::Error;

pub const NO_SDK: Error = Error::NotFound("SDK version");
pub const NO_SCM: Error = Error::NotFound("script version");

/// The version a script sets with `name="1.2.3"`.
pub fn named(script: &str, name: &str) -> Option<String> {
    let (_, rest) = script.split_once(&format!("{name}=\""))?;
    let (version, _) = rest.split_once('"')?;
    Some(version.into())
}

/// The first of the strings that is a version of so many numbers.
pub fn first_of_length(strings: &[String], length: usize) -> Option<String> {
    let is_version = |text: &&String| {
        let parts: Vec<&str> = text.split('.').collect();
        parts.len() == length && parts.iter().all(|part| part.parse::<u32>().is_ok())
    };
    strings.iter().find(is_version).cloned()
}
