/// What JavaScript's `encodeURI` leaves as it is, next to letters and digits.
const UNESCAPED: &[u8] = b";,/?:@&=+$-_.!~*'()#";

/// The URL as the scripts put it on the wire before signing: encoded if it was not, quotes always.
pub fn normalize(url: &str) -> String {
    let encoded = if url.contains('%') {
        url.to_string()
    } else {
        encode(url)
    };
    match encoded.split_once('?') {
        Some((path, query)) => format!("{path}?{}", query.replace('\'', "%27")),
        None => encoded,
    }
}

pub fn query(url: &str) -> &str {
    url.split_once('?').map_or("", |(_, query)| query)
}

pub fn without_scheme(url: &str) -> &str {
    ["https://", "http://", "//"]
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme))
        .unwrap_or(url)
}

/// What follows the host, up to the query.
pub fn path(url: &str) -> &str {
    let before_query = url.split('?').next().unwrap_or_default();
    let from_host = without_scheme(before_query);
    from_host.find('/').map_or("/", |start| &from_host[start..])
}

/// JavaScript's `decodeURIComponent`.
pub fn decode(text: &str) -> String {
    let mut parts = text.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let escaped = part
            .get(..2)
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                bytes.extend(&part.as_bytes()[2..]);
            }

            None => {
                bytes.push(b'%');
                bytes.extend(part.as_bytes());
            }
        }
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn append(url: &str, name: &str, value: &str) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}{name}={value}")
}

/// JavaScript's `encodeURI`.
fn encode(url: &str) -> String {
    url.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || UNESCAPED.contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn encodes_only_what_is_not_encoded_yet() {
        assert_eq!(normalize("https://h/a?q=a b'"), "https://h/a?q=a%20b%27");
        assert_eq!(normalize("https://h/a?q=a%20b'"), "https://h/a?q=a%20b%27");
    }
}
