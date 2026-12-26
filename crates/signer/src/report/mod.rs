//! The device reports: all the scripts find out about the browser, which a page sends before anything else.

mod extra;
mod main;
mod numbering;

use crate::build::{Build, ExtraScript};
use crate::device::Device;
use crate::json::object;
use crate::runtime::Runtime;
use crate::seal::seal_report;
use crate::state::{Loading, PageState};

pub const CONTENT_TYPE: &str = "text/plain;charset=UTF-8";

const MAIN_SITE: u32 = 1988;
const LOGIN: u32 = 368_462;
/// The main site, and the login it embeds.
const APPS: [u32; 2] = [MAIN_SITE, LOGIN];

/// The scripts wait this long for a network address before they send what they collected. It varies a little.
fn collection_gap(runtime: &mut impl Runtime) -> u64 {
    350 + u64::from(runtime.random() % 450)
}

/// Where a page sends its reports, and as which visitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportTarget {
    pub url: String,
    pub visitor_id: String,
}

/// A signed report, to be sent as a POST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

/// What a report is made of.
pub struct Subject<'a> {
    device: &'a Device,
    build: &'a Build,
    pub state: &'a PageState,
    visitor_id: &'a str,
    loading: Loading,
    /// When the script looked, in Unix milliseconds.
    collected: u64,
    /// When the report leaves the browser, in Unix milliseconds.
    sent_at: u64,
}

impl<'a> Subject<'a> {
    pub fn new(
        device: &'a Device,
        build: &'a Build,
        state: &'a mut PageState,
        visitor_id: &'a str,
        runtime: &mut impl Runtime,
    ) -> Self {
        let sent_at = runtime.unix_milliseconds();
        let collected = sent_at - collection_gap(runtime);
        let loading = state
            .loading
            .get_or_insert_with(|| Loading::draw(collected, runtime));

        Self {
            loading: *loading,
            device,
            build,
            state,
            visitor_id,
            collected,
            sent_at,
        }
    }

    /// The body of the main script's report.
    pub fn describe(&self, runtime: &mut impl Runtime) -> String {
        pack(main::describe(self).get(), self.sent_at, runtime)
    }

    /// The body of the extra script's report. Nothing for a script that numbers no fields.
    pub fn describe_graphics(
        &self,
        script: &ExtraScript,
        runtime: &mut impl Runtime,
    ) -> Option<String> {
        let numbering = script.numbering.as_ref()?;
        // The extra script's own run time, which varies per load.
        let extra_running = 1500 + u64::from(runtime.random() % 2500);
        let extra_init = 2 + u64::from(runtime.random() % 8);
        let end = runtime.random() >> 1;
        let fields = extra::describe(self, script, extra_running, extra_init);
        let data = numbering::encode(&fields, numbering, script.seed, end);

        let report = object! {
            "msgMeta": object! {
                "msgType": 1,
                "msgSrcProp": 2,
                "msgProtocol": 4,
                "aid": LOGIN,
                "aidList": APPS,
            },
            "customInit": object! { "ttwid": self.visitor_id },
            "ecData": object! { "version": 1, "sk": script.issued_at, "data": data },
        };
        Some(pack(report.get(), self.sent_at, runtime))
    }
}

fn pack(report: &str, sent_at: u64, runtime: &mut impl Runtime) -> String {
    let body = object! {
        "magic": 538_969_122,
        "version": 1,
        "dataType": 8,
        "strData": seal_report(report.as_bytes(), runtime),
        "tspFromClient": sent_at,
    };
    body.get().into()
}
