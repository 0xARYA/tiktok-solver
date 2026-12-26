use serde::{Deserialize, Serialize};

use crate::runtime::Runtime;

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
    /// Known from the page's first report on.
    #[serde(default)]
    pub loading: Option<Loading>,
}

/// How the page loaded. All but the first are milliseconds since it was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loading {
    /// In Unix milliseconds.
    pub opened_at: u64,
    pub main_script_started: u64,
    pub settings_requested: u64,
    pub settings_received: u64,
    pub extra_script_started: u64,
}

impl Loading {
    /// Of a page whose first report is collected now.
    pub(crate) fn draw(collected: u64, runtime: &mut impl Runtime) -> Self {
        let mut up_to = |limit: u32| u64::from(runtime.random() % limit);
        let main_script_started = 3 + up_to(6);
        let settings_requested = 200 + up_to(900);
        let settings_received = settings_requested + 150 + up_to(1500);
        let extra_script_started = settings_received + 200 + up_to(700);
        let reported = extra_script_started + 500 + up_to(3000);

        Self {
            opened_at: collected - reported,
            main_script_started,
            settings_requested,
            settings_received,
            extra_script_started,
        }
    }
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
