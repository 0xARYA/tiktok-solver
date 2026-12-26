use serde::{Deserialize, Serialize};

/// What changes while one page stays open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageState {
    pub gnarly_seed: u32,
    pub dynosaur_seed: u32,
    /// The page's host and path, as the scripts report it.
    pub location: String,
    pub ms_token: String,
    pub interaction: Interaction,
    /// All the page has made, signed or not.
    pub total_requests: u32,
    pub signed_requests: u32,
    pub frontier_signatures: u32,
}

/// The input a page has seen so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interaction {
    pub moved: bool,
    pub clicked: bool,
    pub typed: bool,
    /// The pointer averages more than 50 pixels per millisecond.
    pub moved_fast: bool,
    /// Keys average less than two milliseconds apart.
    pub typed_fast: bool,
    /// Touches on a device without touch support.
    pub impossible_touch: bool,
    /// Events a script made rather than the browser.
    pub untrusted: bool,
}

impl Interaction {
    /// The page of someone who has used the mouse and the keyboard.
    pub fn by_hand() -> Self {
        Self {
            moved: true,
            clicked: true,
            typed: true,
            ..Self::default()
        }
    }
}
