use std::collections::VecDeque;

use serde::Deserialize;
use signer::Runtime;

/// The page's clock, in milliseconds, and the random numbers it drew, in order.
#[derive(Deserialize)]
pub struct Inputs {
    pub now: u64,
    pub random: VecDeque<u32>,
}

/// Runs dry where the original drew less, which then shows as a difference.
impl Runtime for Inputs {
    fn unix_milliseconds(&mut self) -> u64 {
        self.now
    }

    fn random(&mut self) -> u32 {
        self.random.pop_front().unwrap_or_default()
    }
}
