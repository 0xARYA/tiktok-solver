use std::sync::Arc;

use crate::build::Build;
use crate::device::Device;
use crate::page::Page;
use crate::recipe::Recipe;
use crate::runtime::{Runtime, SystemRuntime};
use crate::state::{Interaction, PageState};

/// Before a page signs anything, the scripts have asked for their settings and for the extra script.
const REQUESTS_OF_THE_SCRIPTS: u32 = 2;

/// Signs as one device on pages of one build. Clones share what was worked out for the two.
#[derive(Clone)]
pub struct Signer(Arc<Identity>);

impl Signer {
    pub fn new(build: &Build, device: Device) -> Self {
        Self(Arc::new(Identity {
            recipe: Recipe::new(build, &device),
            build: build.clone(),
            device,
        }))
    }

    /// Opens the page at this address, such as `https://www.tiktok.com/explore`, as one already used by
    /// hand: without any input, TikTok refuses the requests of a visitor who has no token yet.
    pub fn open(&self, page_url: &str) -> Page {
        self.open_in(SystemRuntime, page_url)
    }

    /// Continues a page from the state [`Page::state`] gave.
    pub fn resume(&self, state: PageState) -> Page {
        self.resume_in(SystemRuntime, state)
    }

    /// [`Signer::open`] with a clock and randomness of the caller's.
    pub fn open_in<E: Runtime>(&self, mut runtime: E, page_url: &str) -> Page<E> {
        let mut seed = || runtime.random() >> 1;
        let state = PageState {
            gnarly_seed: seed(),
            dynosaur_seed: seed(),
            location: self.0.recipe.location_of(page_url).into(),
            ms_token: String::new(),
            interaction: Interaction::by_hand(),
            total_requests: REQUESTS_OF_THE_SCRIPTS,
            signed_requests: 0,
            frontier_signatures: 0,
            first_tokens: Vec::new(),
            reports: 0,
            loading: None,
        };

        self.resume_in(runtime, state)
    }

    /// [`Signer::resume`] with a clock and randomness of the caller's.
    pub fn resume_in<E: Runtime>(&self, runtime: E, state: PageState) -> Page<E> {
        Page {
            identity: self.0.clone(),
            state,
            runtime,
        }
    }
}

pub(crate) struct Identity {
    pub recipe: Recipe,
    pub build: Build,
    pub device: Device,
}
