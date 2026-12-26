use std::collections::VecDeque;

use serde::Deserialize;
use signer::{Canvas, Device, EnvironmentChecks, Runtime};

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

/// The part of a device that signatures depend on.
#[derive(Deserialize)]
pub struct SignedDevice {
    user_agent: String,
    canvas: String,
    checks: EnvironmentChecks,
}

impl From<SignedDevice> for Device {
    fn from(signed: SignedDevice) -> Self {
        Self {
            user_agent: signed.user_agent,
            canvas: Canvas {
                signature_drawing: signed.canvas,
                ..Canvas::default()
            },
            checks: signed.checks,
            ..Self::default()
        }
    }
}
