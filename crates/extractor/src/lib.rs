//! Extracts what signing needs from TikTok's pages and scripts: above all the [`Build`](signer::Build) of a release.

mod build;
mod error;
mod extra_script;
mod page;
mod settings;
mod stack_machine;
mod versions;

pub use build::{extract_build, read_release};
pub use error::{Error, Result};
pub use extra_script::ExtraSource;
pub use page::{main_script_url, report_target, settings_url};
pub use settings::Settings;
