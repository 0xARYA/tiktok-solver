use std::time::{SystemTime, UNIX_EPOCH};

/// The clock and the random numbers of the page being signed for.
pub trait Runtime {
    fn unix_milliseconds(&mut self) -> u64;
    fn random(&mut self) -> u32;

    /// The key of one sealed signature.
    fn random_key(&mut self) -> [u32; 12] {
        std::array::from_fn(|_| self.random())
    }

    fn unix_seconds(&mut self) -> u32 {
        (self.unix_milliseconds() / 1000) as u32
    }

    /// JavaScript's `Math.floor(Math.random() * limit)`.
    fn random_below(&mut self, limit: u8) -> u8 {
        ((u64::from(self.random()) * u64::from(limit)) >> 32) as u8
    }
}

/// The system's clock and randomness.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRuntime;

impl Runtime for SystemRuntime {
    fn unix_milliseconds(&mut self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("the clock is past 1970")
            .as_millis() as u64
    }

    fn random(&mut self) -> u32 {
        getrandom::u32().expect("the system provides randomness")
    }

    /// Asks the system once, which costs as much as a single number does.
    fn random_key(&mut self) -> [u32; 12] {
        let mut bytes = [0; 48];
        getrandom::fill(&mut bytes).expect("the system provides randomness");

        let (words, _) = bytes.as_chunks();
        std::array::from_fn(|index| u32::from_ne_bytes(words[index]))
    }
}
