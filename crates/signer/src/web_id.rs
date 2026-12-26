use crate::runtime::{Runtime, SystemRuntime};

/// The cookie that holds [`web_id`].
pub const WEB_ID_COOKIE: &str = "s_v_web_id";

const LETTERS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// The id a browser makes up on its first visit and keeps in the cookie [`WEB_ID_COOKIE`].
/// Seller Center and the login endpoints also want it in the URL, as `verifyFp` and `fp`, before signing.
pub fn web_id() -> String {
    web_id_in(&mut SystemRuntime)
}

/// Laid out like a version 4 UUID, whose version and variant stand at 14 and 19.
fn web_id_in(runtime: &mut impl Runtime) -> String {
    let now = base36(runtime.unix_milliseconds());
    let characters: String = (0..36)
        .map(|position| match position {
            8 | 13 | 18 | 23 => '_',
            14 => '4',
            19 => letter(runtime.random_below(62) & 3 | 8),
            _ => letter(runtime.random_below(62)),
        })
        .collect();

    format!("verify_{now}_{characters}")
}

fn letter(index: u8) -> char {
    char::from(LETTERS[usize::from(index)])
}

fn base36(mut number: u64) -> String {
    let mut digits = Vec::new();
    while number > 0 {
        digits.push(char::from_digit((number % 36) as u32, 36).expect("a digit is below 36"));
        number /= 36;
    }

    digits.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counted(u32);

    impl Runtime for Counted {
        fn unix_milliseconds(&mut self) -> u64 {
            1_798_268_034_123
        }

        fn random(&mut self) -> u32 {
            self.0 = self.0.wrapping_add(2_654_435_761);
            self.0
        }
    }

    /// Made by Seller Center's own function from the same clock and random numbers.
    #[test]
    fn matches_the_original_script() {
        let expected = "verify_my42cvgr_cEqT5hKw_YBnP_42eG_BV7k_MyaDpR4gIvX9";
        assert_eq!(web_id_in(&mut Counted(0)), expected);
    }
}
