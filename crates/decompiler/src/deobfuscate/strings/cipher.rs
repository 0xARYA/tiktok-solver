use std::collections::HashMap;

use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};

/// The one-to-one character mapping that encodes each entry of a string array.
pub struct Cipher {
    translations: HashMap<char, char>,
}

impl Cipher {
    /// Reads both alphabets from a decoder that evaluates
    /// `CIPHER.indexOf(c) == -1 ? c : PLAIN[CIPHER.indexOf(c)]` for every character.
    pub fn from_decoder(decoder: &Function) -> Option<Self> {
        let mut alphabets = Alphabets::default();
        alphabets.visit_function_body(decoder.body.as_ref()?);

        let (cipher, plain) = (alphabets.cipher?, alphabets.plain?);
        (cipher.len() == plain.len()).then(|| Self {
            translations: cipher.chars().zip(plain.chars()).collect(),
        })
    }

    pub fn decode(&self, entry: &str) -> String {
        entry
            .chars()
            .map(|character| {
                let translation = self.translations.get(&character);
                translation.copied().unwrap_or(character)
            })
            .collect()
    }
}

/// The strings the decoder looks characters up in: `CIPHER.indexOf(...)` and `PLAIN[...]`.
#[derive(Default)]
struct Alphabets<'a> {
    cipher: Option<&'a str>,
    plain: Option<&'a str>,
}

impl<'a> Visit<'a> for Alphabets<'a> {
    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if member.property.name == "indexOf"
            && let Expression::StringLiteral(alphabet) = &member.object
        {
            self.cipher = alphabet.value.as_str();
        }

        walk::walk_static_member_expression(self, member);
    }

    fn visit_computed_member_expression(&mut self, member: &ComputedMemberExpression<'a>) {
        if let Expression::StringLiteral(alphabet) = &member.object {
            self.plain = alphabet.value.as_str();
        }

        walk::walk_computed_member_expression(self, member);
    }
}
