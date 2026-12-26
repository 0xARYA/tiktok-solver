//! Signs again what real browsers sent. Captures hold tokens, so they stay out of the repository.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use signer::{Build, Device, PageState, Request, Signer, Signing};

use crate::inputs::Inputs;

#[derive(Deserialize)]
struct CapturedRequest {
    device: Device,
    state: CapturedState,
    url: String,
    body: String,
    #[serde(flatten)]
    inputs: CapturedInputs,
    signed_url: String,
}

#[derive(Deserialize)]
struct CapturedState {
    #[serde(flatten)]
    page: PageState,
    /// Real pages sign a few requests before the extra script arrives. The signer has no need to.
    extra_loaded: bool,
}

#[derive(Deserialize)]
struct CapturedInputs {
    clock: Vec<u64>,
    random: Vec<u32>,
}

impl From<CapturedInputs> for Inputs {
    fn from(CapturedInputs { clock, random }: CapturedInputs) -> Self {
        Self {
            now: clock[0],
            random: random.into(),
        }
    }
}

fn read<T: DeserializeOwned>(file: &str) -> T {
    let captured = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/captured");
    let text = std::fs::read_to_string(format!("{captured}/{file}")).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{file}: {error}"))
}

fn assert_signs_like(build: &Build, captured: Vec<CapturedRequest>) {
    assert!(!captured.is_empty());

    for request in captured {
        let signer = Signer::new(build, request.device);
        let mut page = signer.resume_in(Inputs::from(request.inputs), request.state.page);

        let signed = page.sign(Request::post(&request.url, request.body.as_bytes(), ""));
        assert_eq!(signed.url, request.signed_url);
    }
}

#[test]
#[ignore = "needs samples/captured/signatures.json"]
fn signs_like_captured_pages() {
    let mut captured: Vec<CapturedRequest> = read("signatures.json");
    captured.retain(|request| request.state.extra_loaded);

    assert_signs_like(&read("build.json"), captured);
}

#[test]
#[ignore = "needs samples/captured/signatures-5.2.json"]
fn signs_like_captured_pages_of_sdk_5_2_0() {
    let build = Build {
        sdk_version: "5.2.0".into(),
        scm_version: "1.0.0.347".into(),
        signing: Signing::Gnarly,
    };

    assert_signs_like(&build, read("signatures-5.2.json"));
}

#[test]
#[ignore = "needs samples/captured/info.json"]
fn seals_a_captured_info_header() {
    #[derive(Deserialize)]
    struct Captured {
        info: String,
        #[serde(flatten)]
        inputs: CapturedInputs,
        header: String,
    }

    let captured: Captured = read("info.json");
    let device = Device {
        info: captured.info,
        ..read::<Vec<CapturedRequest>>("signatures.json")
            .remove(0)
            .device
    };
    let signer = Signer::new(&read("build.json"), device);

    // Opening a page draws two numbers for its seeds.
    let mut inputs = Inputs::from(captured.inputs);
    inputs.random.extend([0, 0]);
    inputs.random.rotate_right(2);
    let mut page = signer.open_in(inputs, "");
    assert_eq!(page.info_header(), ("X-Mssdk-Info", captured.header));
}
