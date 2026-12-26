//! The device reports: all the scripts find out about the browser. A page sends the main script's before its first
//! request, and the extra script's a little later.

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

/// The scripts wait this long for a network address before they send what they collected.
const COLLECTED_MILLISECONDS_AGO: u64 = 520;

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
    state: &'a PageState,
    visitor_id: &'a str,
    loading: Loading,
    /// When the script looked, in Unix milliseconds.
    collected: u64,
}

impl<'a> Subject<'a> {
    pub fn new(
        device: &'a Device,
        build: &'a Build,
        state: &'a mut PageState,
        visitor_id: &'a str,
        runtime: &mut impl Runtime,
    ) -> Self {
        let collected = runtime.unix_milliseconds() - COLLECTED_MILLISECONDS_AGO;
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
        }
    }

    /// The body of the main script's report.
    pub fn describe(&self, runtime: &mut impl Runtime) -> String {
        pack(main::describe(self).get(), self.collected, runtime)
    }

    /// The body of the extra script's report. Nothing for a script that numbers no fields.
    pub fn describe_again(
        &self,
        script: &ExtraScript,
        runtime: &mut impl Runtime,
    ) -> Option<String> {
        let numbering = script.numbering.as_ref()?;
        let end = runtime.random() >> 1;
        let data = numbering::encode(&extra::describe(self, script), numbering, script.seed, end);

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
        Some(pack(report.get(), self.collected, runtime))
    }
}

fn pack(report: &str, collected: u64, runtime: &mut impl Runtime) -> String {
    let body = object! {
        "magic": 538_969_122,
        "version": 1,
        "dataType": 8,
        "strData": seal_report(report.as_bytes(), runtime),
        "tspFromClient": collected + COLLECTED_MILLISECONDS_AGO,
    };
    body.get().into()
}
