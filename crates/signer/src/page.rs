use std::sync::Arc;

use crate::build::Signing;
use crate::report::{self, Report, ReportTarget, Subject};
use crate::request::{FrontierSignature, Request, Signed};
use crate::runtime::{Runtime, SystemRuntime};
use crate::signer::Identity;
use crate::state::{Interaction, PageState};
use crate::{info, url};

/// One open page: signs its requests in the order it makes them.
pub struct Page<E = SystemRuntime> {
    pub(crate) identity: Arc<Identity>,
    pub(crate) state: PageState,
    pub(crate) runtime: E,
}

impl<E: Runtime> Page<E> {
    /// What to store to [`resume`](crate::Signer::resume) the page elsewhere.
    pub fn state(&self) -> &PageState {
        &self.state
    }

    /// Takes over the token of a response's `x-ms-token` header.
    pub fn renew_token(&mut self, ms_token: impl Into<String>) {
        let ms_token = ms_token.into();
        if self.state.ms_token.is_empty() {
            self.state.first_tokens.push(ms_token.clone());
        }
        self.state.ms_token = ms_token;
    }

    /// Replaces what the page is taken to have seen of its user.
    pub fn set_interaction(&mut self, interaction: Interaction) {
        self.state.interaction = interaction;
    }

    /// Counts a request the page makes without signing it, as the scripts do.
    pub fn count_unsigned_request(&mut self) {
        self.state.total_requests += 1;
    }

    pub fn sign(&mut self, request: Request) -> Signed {
        self.state.total_requests += 1;
        self.state.signed_requests += 1;

        let recipe = &self.identity.recipe;
        let url = recipe.sign(&self.state, &request, &mut self.runtime);

        let mut signed = self.signed(url);
        if let Some(content_type) = request.content_type {
            signed.headers.push(("Content-Type", content_type.into()));
        }

        signed
    }

    /// The next report a page makes of its browser, before any other request. There are up to three: the main
    /// script's, once more when that brought the first token, and the extra script's. Every response brings a
    /// token. Nothing after the last one, nor for SDKs before 5.3, whose reports look different.
    pub fn report(&mut self, target: &ReportTarget) -> Option<Report> {
        let Identity { device, build, .. } = &*self.identity;
        let Signing::Dynosaur(extra) = &build.signing else {
            return None;
        };
        // A page that had a token to begin with has no first one to report.
        if self.state.reports == 1 && self.state.first_tokens.is_empty() {
            self.state.reports += 1;
        }

        let runtime = &mut self.runtime;
        let subject = Subject::new(device, build, &mut self.state, &target.visitor_id, runtime);
        let body = match subject.state.reports {
            0 | 1 => subject.describe(runtime),
            2 => subject.describe_graphics(extra, runtime)?,
            _ => return None,
        };
        self.state.reports += 1;

        // Nobody has touched the page yet.
        let interaction = std::mem::take(&mut self.state.interaction);
        let request = Request::post(&target.url, body.as_bytes(), report::CONTENT_TYPE);
        let Signed { url, headers } = self.sign(request);
        self.state.interaction = interaction;

        Some(Report { url, headers, body })
    }

    /// Signs a websocket's URL, whose query the scripts leave as it is.
    /// Nothing for SDKs before 5.3, which cannot sign one.
    pub fn sign_websocket(&mut self, url: &str) -> Option<Signed> {
        let recipe = &self.identity.recipe;
        let query = url::query(url);
        let signature = recipe.uncounted_gnarly(&self.state, query, &[], &mut self.runtime)?;

        // Of what the signature is made of, only these change under `encodeURIComponent`.
        let signature = signature.replace('/', "%2F").replace('=', "%3D");
        Some(self.signed(url::append(url, "X-Gnarly", &signature)))
    }

    /// Signs a query and the payload that goes with it, as the scripts' `frontierSign` and the
    /// signer they hand to websocket clients do.
    pub fn sign_frontier(&mut self, query: &str, payload: Option<&[u8]>) -> FrontierSignature {
        self.state.frontier_signatures += 1;

        let recipe = &self.identity.recipe;
        recipe.sign_frontier(&self.state, query, payload, &mut self.runtime)
    }

    /// The `X-Mssdk-Info` header some endpoints expect.
    pub fn info_header(&mut self) -> (&'static str, String) {
        let host = self.state.location.split('/').next().unwrap_or_default();
        let info = info::header(&self.identity.device, host, &mut self.runtime);
        ("X-Mssdk-Info", info)
    }

    fn signed(&self, url: String) -> Signed {
        Signed {
            url,
            headers: vec![("User-Agent", self.identity.device.user_agent.clone())],
        }
    }
}
