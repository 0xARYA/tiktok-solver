use base64::Engine;
use base64::alphabet::Alphabet;
use base64::engine::general_purpose::{GeneralPurpose, PAD};
use rc4::{KeyInit, Rc4, StreamCipher};
use serde::Deserialize;
use signer::ReportTarget;

use crate::error::{Error, Result};

const NO_CONFIG: Error = Error::NotFound("script configuration of the page");

const MAIN_SCRIPT: &str = "/webmssdk.js";

/// The app id of the main site, the only one on SDK 5.3.
const MAIN_SITE: u32 = 1988;

/// The scripts' own base64.
const BASE64: GeneralPurpose = {
    let alphabet = "Dkdpgh4ZKsQB80/Mfvw36XI1R25-WUAlEi7NLboqYTOPuzmFjJnryx9HVGcaStCe";
    match Alphabet::new(alphabet) {
        Ok(alphabet) => GeneralPurpose::new(&alphabet, PAD),
        Err(_) => panic!("64 different characters"),
    }
};

/// The address of the main script an HTML page runs.
///
/// Most pages name one release. Where a page names two, one is a default its gateway puts in every page
/// as JSON, and the page's own `script` element is the one that loads.
pub fn main_script_url(html: &str) -> Result<&str> {
    let is_main = |url: &&str| url.ends_with(MAIN_SCRIPT);
    let loaded = html
        .split("<script")
        .skip(1)
        .filter_map(|element| {
            let (attributes, _) = element.split_once('>')?;
            let (_, source) = attributes.split_once("src=\"")?;
            source.split('"').next()
        })
        .find(is_main);

    loaded
        .or_else(|| html.split('"').find(is_main))
        .ok_or(Error::NotFound("main script of the page"))
}

/// The address an HTML page gets its [`Settings`](crate::Settings) from. Only pages on SDK 5.3 have any.
pub fn settings_url(html: &str, page_url: &str) -> Result<String> {
    let config = Config::of(html).ok_or(NO_CONFIG)?;

    let location = page_url
        .split_once("://")
        .map_or(page_url, |(_, rest)| rest);
    let location = location.split(['?', '#']).next().unwrap_or_default();
    let query = format!(
        "aid={MAIN_SITE}&region={}&location={location}",
        config.region
    );

    let [key, ..] = getrandom::u32()
        .expect("the system provides randomness")
        .to_ne_bytes();
    let query = encrypt(&query, key);

    Ok(format!(
        "https://{}/web/resource?eq={query}",
        config.report_domain
    ))
}

/// Where an HTML page on SDK 5.3 reports its browser, and the id it gave the visitor.
pub fn report_target(html: &str) -> Result<ReportTarget> {
    let config = Config::of(html).ok_or(NO_CONFIG)?;
    let visitor_id = html
        .split_once("\"wid\":\"")
        .and_then(|(_, rest)| rest.split('"').next())
        .ok_or(Error::NotFound("visitor id of the page"))?;

    Ok(ReportTarget {
        url: format!("https://{}/web/report", config.report_domain),
        visitor_id: visitor_id.into(),
    })
}

/// What a page tells its main script.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    region: String,
    report_domain: String,
}

impl Config {
    fn of(html: &str) -> Option<Self> {
        let (_, json) = html.split_once("\"mssdk\":")?;
        let mut values = serde_json::Deserializer::from_str(json).into_iter();
        values.next()?.ok()
    }
}

/// RC4 under a one-byte key, which goes in front.
fn encrypt(text: &str, key: u8) -> String {
    let mut sealed = text.as_bytes().to_vec();
    Rc4::new(&[key].into()).apply_keystream(&mut sealed);
    sealed.insert(0, key);

    BASE64.encode(sealed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: &str = r#"<script type="application/json">{"mssdk":{"js":"https://cdn/webmssdk/1.0.0.422/webmssdk.js"}}</script>"#;

    #[test]
    fn prefers_the_script_the_page_loads() {
        let own = r#"<script defer="defer"id="loadWebmssdk"src="https://cdn/webmssdk/1.0.0.347/webmssdk.js"onload="ready()"></script>"#;
        let page = format!("{DEFAULT}{own}");

        let url = main_script_url(&page).unwrap();
        assert_eq!(url, "https://cdn/webmssdk/1.0.0.347/webmssdk.js");
    }

    #[test]
    fn falls_back_to_the_default() {
        let url = main_script_url(DEFAULT).unwrap();
        assert_eq!(url, "https://cdn/webmssdk/1.0.0.422/webmssdk.js");
        assert!(main_script_url("<script src=\"/app.js\"></script>").is_err());
    }

    /// The key and the result are a real page's.
    #[test]
    fn encrypts_as_the_original_script() {
        let query = "aid=1988&region=sg-tiktok&location=www.tiktok.com/explore";
        let expected =
            "yUuRWEaPT27JPx-S6oBLuSwUFFWrSVlFxXLLrLfYiJ115odJy55ygrI0s6yycfVzJAgmynQPHPTBBj==";
        assert_eq!(encrypt(query, 209), expected);
    }

    #[test]
    fn reports_as_the_visitor_of_the_page() {
        let page = r#"{"mssdk":{"region":"ttp","reportDomain":"mssdk.tiktokw.us"}}{"wid":"77"}"#;

        let target = report_target(page).unwrap();
        assert_eq!(target.url, "https://mssdk.tiktokw.us/web/report");
        assert_eq!(target.visitor_id, "77");
    }

    #[test]
    fn asks_the_host_the_page_names() {
        let page =
            r#"{"mssdk":{"js":"…","region":"ttp","reportDomain":"mssdk.tiktokw.us"},"other":{}}"#;

        let url = settings_url(page, "https://www.tiktok.com/explore?lang=en").unwrap();
        assert!(url.starts_with("https://mssdk.tiktokw.us/web/resource?eq="));
        assert!(settings_url("<html></html>", "https://www.tiktok.com/").is_err());
    }
}
