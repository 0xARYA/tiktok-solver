//! How names and strings are written in JavaScript source.

pub fn is_identifier(name: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphabetic() || letter == '_' || letter == '$';
    name.starts_with(is_letter)
        && name
            .chars()
            .all(|character| is_letter(character) || character.is_ascii_digit())
}

/// Whether the word means something of its own to JavaScript, in sloppy mode as well.
pub fn is_reserved_word(word: &str) -> bool {
    const RESERVED: &str = " break case catch class const continue debugger default delete do else enum export extends false finally for function if import in instanceof new null return super switch this throw true try typeof var void while with ";
    RESERVED.contains(&format!(" {word} "))
}

/// A double-quoted JavaScript string literal.
pub fn string_literal(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');

    for character in text.chars() {
        match character {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            control if (control as u32) < 0x20 || matches!(control, '\u{2028}' | '\u{2029}') => {
                literal.push_str(&format!("\\u{:04x}", control as u32));
            }
            other => literal.push(other),
        }
    }

    literal + "\""
}

#[cfg(test)]
mod tests {
    use super::string_literal;

    #[test]
    fn escapes_quotes_and_control_characters() {
        assert_eq!(string_literal("a\"b\\c\n\u{1}"), r#""a\"b\\c\n\u0001""#);
    }
}
