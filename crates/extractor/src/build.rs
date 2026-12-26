use signer::{Build, Signing};

use crate::error::{Error, Result};
use crate::extra_script::{self, ExtraSource};
use crate::{stack_machine, versions};

/// The proof `X-Dynosaur` carries. Scripts that make another signature know nothing of it.
const EXTRA_PROOF: &str = "exBundleProof";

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
}
