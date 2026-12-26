use crate::bogus::{self, Bogus};
use crate::build::{Build, Signing};
use crate::device::Device;
use crate::digest::{hex, md5};
use crate::dynosaur::Dynosaur;
use crate::fingerprint::Fingerprint;
use crate::gnarly::{Gnarly, Version};
use crate::legacy::Legacy;
use crate::request::{FrontierSignature, Request};
use crate::runtime::Runtime;
use crate::state::PageState;
use crate::url;

/// How a build signs, with everything worked out that stays the same for the device.
pub enum Recipe {
    Legacy(Legacy),
    Gnarly {
        environment_code: u32,
        bogus: Bogus,
        gnarly: Gnarly,
    },
    Dynosaur {
        environment_code: u32,
        dynosaur: Dynosaur,
        gnarly: Gnarly,
    },
}

impl Recipe {
    pub fn new(build: &Build, device: &Device) -> Self {
        let fingerprint = Fingerprint::of(device);
        let gnarly = |version| Gnarly::new(build, version, device, fingerprint);
        let with_bogus = |version| Self::Gnarly {
            environment_code: fingerprint.environment_code,
            bogus: Bogus::new(device, fingerprint),
            gnarly: gnarly(version),
        };

        match &build.signing {
            Signing::Legacy => Self::Legacy(Legacy::new(device, fingerprint)),
            Signing::EarlyGnarly => with_bogus(Version::Early),
            Signing::Gnarly => with_bogus(Version::Counting),
            Signing::Dynosaur(extra) => Self::Dynosaur {
                environment_code: fingerprint.environment_code,
                dynosaur: Dynosaur::new(build, extra, device, fingerprint),
                gnarly: gnarly(Version::WithPageCode),
            },
        }
    }

    /// What a page's `location` is to this build: its host and path, and for SDK 5.0 its query too.
    pub fn location_of<'a>(&self, page_url: &'a str) -> &'a str {
        let location = url::without_scheme(page_url);
        match self {
            Self::Legacy(_) => location,
            _ => location.split('?').next().unwrap_or_default(),
        }
    }

    /// The URL with its signature. The page has already counted the request.
    pub fn sign(&self, state: &PageState, request: &Request, runtime: &mut impl Runtime) -> String {
        let url = url::normalize(request.url);
        let body = request.body;

        match self {
            Self::Legacy(legacy) => {
                let url = url::append(&url, "msToken", &state.ms_token);
                legacy.sign(state, &url, request, runtime)
            }

            Self::Gnarly {
                environment_code,
                bogus,
                gnarly,
            } => {
                let url = url::append(&url, "msToken", &state.ms_token);
                let query = url::query(&url);

                let bogus = bogus.sign(*environment_code, state, query, body, runtime);
                let gnarly = gnarly.sign(state, query, body, runtime);

                let url = url::append(&url, "X-Bogus", &bogus);
                url::append(&url, "X-Gnarly", &gnarly)
            }

            Self::Dynosaur {
                dynosaur, gnarly, ..
            } => {
                let dynosaur = dynosaur.sign(state, url::query(&url), body, runtime);
                let url = url::append(&url, "X-Dynosaur", &dynosaur);
                let url = url::append(&url, "msToken", &state.ms_token);

                let gnarly = gnarly.sign(state, url::query(&url), body, runtime);
                let url = url::append(&url, "X-Bogus", "1");
                url::append(&url, "X-Gnarly", &gnarly)
            }
        }
    }

    pub fn sign_frontier(
        &self,
        state: &PageState,
        query: &str,
        payload: Option<&[u8]>,
        runtime: &mut impl Runtime,
    ) -> FrontierSignature {
        let environment_code = self.frontier_environment_code(state);
        let digest = payload.map(md5);

        let bogus_digest = digest.unwrap_or_default();
        let bogus = bogus::sign_frontier(environment_code, state, &bogus_digest, runtime);

        let gnarly_digest = digest.map(|digest| hex(&digest)).unwrap_or_default();
        let gnarly = self.uncounted_gnarly(state, query, gnarly_digest.as_bytes(), runtime);

        FrontierSignature { bogus, gnarly }
    }

    /// `X-Gnarly` outside the page's own requests, which are the only ones it counts. Made since SDK 5.3.
    pub fn uncounted_gnarly(
        &self,
        state: &PageState,
        query: &str,
        payload: &[u8],
        runtime: &mut impl Runtime,
    ) -> Option<String> {
        let Self::Dynosaur { gnarly, .. } = self else {
            return None;
        };

        let uncounted = PageState {
            total_requests: 0,
            signed_requests: 0,
            ..state.clone()
        };
        Some(gnarly.sign(&uncounted, query, payload, runtime))
    }

    fn frontier_environment_code(&self, state: &PageState) -> u32 {
        match self {
            Self::Legacy(legacy) => legacy.frontier_environment_code(state),
            Self::Gnarly {
                environment_code, ..
            }
            | Self::Dynosaur {
                environment_code, ..
            } => *environment_code,
        }
    }
}
