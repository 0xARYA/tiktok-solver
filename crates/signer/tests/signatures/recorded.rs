//! What one release of each SDK version signed in a fake browser: on an untouched page, a used one and one
//! that looks like a bot.

use serde::Deserialize;
use signer::{Build, Device, Interaction, Request, Signer};

use crate::inputs::Inputs;

const SDK_VERSIONS: [&str; 5] = ["5.0.0", "5.1.0", "5.2.0", "5.3.3", "5.3.4"];

#[derive(Deserialize)]
struct Recording {
    build: Build,
    pages: Vec<RecordedPage>,
}

/// One page from its opening on: its requests in order, then the signatures for the push service and a
/// websocket, then the info header.
#[derive(Deserialize)]
struct RecordedPage {
    name: String,
    device: Device,
    url: String,
    ms_token: String,
    interaction: Interaction,
    #[serde(flatten)]
    inputs: Inputs,
    requests: Vec<RecordedRequest>,
    frontier: RecordedFrontier,
    /// Of a websocket with the same query, where the script signs one.
    websocket_gnarly: Option<String>,
    info_header: String,
}

#[derive(Deserialize)]
struct RecordedRequest {
    url: String,
    #[serde(flatten)]
    body: Option<Body>,
    signed_url: String,
}

#[derive(Deserialize)]
struct Body {
    #[serde(rename = "body")]
    text: String,
    content_type: String,
}

#[derive(Deserialize)]
struct RecordedFrontier {
    query: String,
    payload: String,
    bogus: String,
    gnarly: Option<String>,
}

#[test]
fn signs_like_a_release_of_every_sdk() {
    for sdk_version in SDK_VERSIONS {
        let recordings = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/signatures/recordings");
        let recording =
            std::fs::read_to_string(format!("{recordings}/{sdk_version}.json")).unwrap();
        let recording: Recording = serde_json::from_str(&recording).unwrap();

        for page in recording.pages {
            assert_signs_like(&recording.build, page);
        }
    }
}

fn assert_signs_like(build: &Build, recorded: RecordedPage) {
    let place = format!("{}, page \"{}\"", build.sdk_version, recorded.name);

    let signer = Signer::new(build, recorded.device);
    let mut page = signer.open_in(recorded.inputs, &recorded.url);
    page.renew_token(&recorded.ms_token);
    page.set_interaction(recorded.interaction);

    for request in &recorded.requests {
        let signed = page.sign(unsigned(request));
        assert_eq!(signed.url, request.signed_url, "{place}");
    }

    let frontier = recorded.frontier;
    let signature = page.sign_frontier(&frontier.query, Some(frontier.payload.as_bytes()));
    assert_eq!(signature.bogus, frontier.bogus, "{place}");
    assert_eq!(signature.gnarly, frontier.gnarly, "{place}");

    if let Some(gnarly) = recorded.websocket_gnarly {
        let url = format!("wss://host/?{}", frontier.query);
        let gnarly = gnarly.replace('/', "%2F").replace('=', "%3D");
        let signed = page.sign_websocket(&url).unwrap();
        assert_eq!(signed.url, format!("{url}&X-Gnarly={gnarly}"), "{place}");
    }

    let (_, info_header) = page.info_header();
    assert_eq!(info_header, recorded.info_header, "{place}");
}

fn unsigned(request: &RecordedRequest) -> Request<'_> {
    match &request.body {
        Some(body) => Request::post(&request.url, body.text.as_bytes(), &body.content_type),
        None => Request::get(&request.url),
    }
}
