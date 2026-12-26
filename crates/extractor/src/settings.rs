use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rc4::{KeyInit, Rc4, StreamCipher};
use serde::Deserialize;

use crate::error::{Error, Result};

/// What the server tells a page through `/web/resource`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub server_proof: String,
    pub extra_script_url: String,
    /// When the server issued the proof, in Unix milliseconds.
    pub issued_at: u64,
}

impl Settings {
    /// Reads the response body.
    pub fn read(response: &str) -> Result<Self> {
        let envelope: Envelope = parse(response.as_bytes())?;
        let content: Content = parse(&decrypt(&envelope.content)?)?;
        let extra = content
            .srilinks
            .into_iter()
            .find(|link| link.url.contains("webmssdk_ex"))
            .ok_or(Error::NotFound("link to the extra script"))?;

        Ok(Self {
            server_proof: content.ex_bundle_proof,
            extra_script_url: extra.url,
            issued_at: extra.issued_at,
        })
    }
}

#[derive(Deserialize)]
struct Envelope {
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Content {
    #[serde(default)]
    ex_bundle_proof: String,
    srilinks: Vec<Link>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Link {
    #[serde(rename = "URL")]
    url: String,
    #[serde(rename = "TS")]
    issued_at: u64,
}

fn parse<'a, T: Deserialize<'a>>(json: &'a [u8]) -> Result<T> {
    serde_json::from_slice(json).map_err(|error| Error::Settings(error.to_string()))
}

/// Base64 of an RC4 key byte and what it enciphers.
fn decrypt(content: &str) -> Result<Vec<u8>> {
    let mut bytes = STANDARD
        .decode(content)
        .map_err(|error| Error::Settings(error.to_string()))?;
    let Some((key, sealed)) = bytes.split_first_mut() else {
        return Err(Error::Settings("no content".into()));
    };

    Rc4::new(&[*key].into()).apply_keystream(sealed);
    Ok(sealed.to_vec())
}
