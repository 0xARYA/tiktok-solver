use signer::{Build, Signing};

use crate::error::{Error, Result};
use crate::extra_script::{self, ExtraSource};
use crate::page::{main_script_url, settings_url};
use crate::settings::Settings;
use crate::{stack_machine, versions};

/// The proof `X-Dynosaur` carries. Scripts that make another signature know nothing of it.
const EXTRA_PROOF: &str = "exBundleProof";

/// Reads the [`Build`] for the release a page runs, fetching the one or two scripts it names with `download`.
///
/// `download` is the caller's HTTP: given a URL, it returns the body. The main site also names a second script
/// in its settings; pages that name none (SDK 5.0 to 5.2) are built from the main script alone.
///
/// `page_html` must be the real page. TikTok sometimes serves a small stand-in page that names no script; fetch
/// the page again until it is the full one (its body is tens of kilobytes) before passing it here.
pub fn read_release(
    page_html: &str,
    page_url: &str,
    mut download: impl FnMut(
        &str,
    )
        -> std::result::Result<String, Box<dyn std::error::Error + Send + Sync>>,
) -> Result<Build> {
    let mut fetch = |url: &str| download(url).map_err(Error::Download);
    let main = fetch(main_script_url(page_html)?)?;

    match settings_url(page_html, page_url) {
        Ok(url) => {
            let settings = Settings::read(&fetch(&url)?)?;
            let source = fetch(&settings.extra_script_url)?;
            extract_build(
                &main,
                Some(ExtraSource {
                    source: &source,
                    settings: &settings,
                }),
            )
        }
        // A page without settings runs no second script.
        Err(Error::NotFound(_)) => extract_build(&main, None),
        Err(error) => Err(error),
    }
}

/// The build of a release. `main` is `webmssdk.js`; only SDK 5.3 needs the extra script.
pub fn extract_build(main: &str, extra: Option<ExtraSource>) -> Result<Build> {
    let main = decompiler::deobfuscate(main)?;
    if let Some(build) = stack_machine::read(&main)? {
        return Ok(build);
    }

    let signing = if main.contains(EXTRA_PROOF) {
        let extra = extra.ok_or(Error::NotFound("extra script"))?;
        Signing::Dynosaur(extra_script::read(extra)?)
    } else {
        Signing::Gnarly
    };

    Ok(Build {
        sdk_version: versions::named(&main, "sdkVersion").ok_or(versions::NO_SDK)?,
        scm_version: versions::named(&main, "scmVersion").ok_or(versions::NO_SCM)?,
        signing,
    })
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use signer::Field;

    use super::*;
    use crate::settings::Settings;

    fn sample(path: &str) -> String {
        let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");
        std::fs::read_to_string(format!("{samples}/{path}")).unwrap()
    }

    fn count(fields: &[Field]) -> usize {
        fields.iter().map(|field| 1 + count(&field.fields)).sum()
    }

    /// Has to give the builds the signer's own tests sign with.
    #[test]
    #[ignore = "needs samples/"]
    fn reads_a_release_of_every_sdk() {
        #[derive(Deserialize)]
        struct Recording {
            build: Build,
        }

        let settings = Settings::read(&sample("settings.json")).unwrap();
        let extra = ExtraSource {
            source: &sample("webmssdk_ex.js"),
            settings: &settings,
        };

        for sdk_version in ["5.0.0", "5.1.0", "5.2.0", "5.3.3", "5.3.4"] {
            let main = sample(&format!("webmssdk-{sdk_version}.js"));
            let recordings = "../crates/signer/tests/signatures/recordings";
            let recording = sample(&format!("{recordings}/{sdk_version}.json"));
            let recording: Recording = serde_json::from_str(&recording).unwrap();

            let mut build = extract_build(&main, Some(extra)).unwrap();
            if let Signing::Dynosaur(extra) = &mut build.signing {
                // Too long to keep in a recording.
                let numbering = extra.numbering.take().unwrap();
                assert_eq!(count(&numbering.fields), 452);
            }
            assert_eq!(build, recording.build);
        }
    }

    /// Served beside the same main scripts as its successors.
    #[test]
    #[ignore = "needs samples/"]
    fn reads_an_extra_script_that_proves_nothing() {
        let extra = ExtraSource {
            source: &sample("webmssdk_ex-without-proof.js"),
            settings: &Settings::read(&sample("settings.json")).unwrap(),
        };

        let build = extract_build(&sample("webmssdk-5.3.3.js"), Some(extra)).unwrap();
        let Signing::Dynosaur(extra) = build.signing else {
            panic!("not SDK 5.3");
        };
        assert!(extra.proof.is_empty());
    }

    #[test]
    #[ignore = "needs samples/"]
    fn refuses_sdk_5_3_without_its_extra_script() {
        let result = extract_build(&sample("webmssdk-5.3.3.js"), None);
        assert!(matches!(result, Err(Error::NotFound(_))));
    }

    #[test]
    #[ignore = "needs samples/"]
    fn refuses_a_script_that_does_not_sign() {
        assert!(extract_build(&sample("webmssdk_ex.js"), None).is_err());
    }

    /// Reads a release end to end, fetching each script the page names through the downloader.
    #[test]
    #[ignore = "needs samples/"]
    fn reads_a_release_through_a_downloader() {
        let html = sample("private/explore.html");
        let build = read_release(&html, "https://www.tiktok.com/explore", |url| {
            let file = if url.contains("webmssdk_ex") {
                "webmssdk_ex.js"
            } else if url.contains("webmssdk") {
                "webmssdk-5.3.3.js"
            } else {
                "settings.json"
            };
            Ok(sample(file))
        })
        .unwrap();

        assert_eq!(build.sdk_version, "5.3.3");
        assert_eq!(build.scm_version, "1.0.0.422");
    }
}
