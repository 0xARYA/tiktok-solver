use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// The pool of encrypted strings; each is XORed against another pool entry as key.
#[derive(Debug)]
pub struct StringPool {
    entries: Vec<String>,
}

impl StringPool {
    pub fn new(entries: Vec<String>) -> Self {
        Self { entries }
    }

    /// Base64, then UTF-8, then a cyclic XOR over UTF-16 code units.
    pub fn decrypt(&self, cipher: usize, key: usize) -> Option<String> {
        let cipher = STANDARD.decode(self.entries.get(cipher)?).ok()?;
        let key: Vec<u16> = self.entries.get(key)?.encode_utf16().collect();
        if key.is_empty() {
            return None;
        }

        let units: Vec<u16> = String::from_utf8_lossy(&cipher)
            .encode_utf16()
            .zip(key.iter().cycle())
            .map(|(unit, key)| unit ^ key)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}
