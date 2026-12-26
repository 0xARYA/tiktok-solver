//! Signs TikTok web requests as a page running `webmssdk` 5.0 to 5.3 does.
//!
//! A [`Signer`] is one browser on one release of TikTok's scripts. It opens [`Page`]s, and a page signs its requests:
//!
//! ```
//! # use signer::{Build, Device, Request, Signer};
//! # fn example(build: Build, device: Device, url: &str) {
//! let signer = Signer::new(&build, device);
//! let mut page = signer.open("https://www.tiktok.com/explore");
//!
//! let signed = page.sign(Request::get(url));
//! // Send `signed.url` with `signed.headers`.
//! # }
//! ```
//!
//! # POST requests
//!
//! The signature covers the body, so send the same bytes.
//!
//! ```
//! # use signer::{Page, Request};
//! # fn example(page: &mut Page, url: &str) {
//! let body = br#"{"count":16}"#;
//! let signed = page.sign(Request::post(url, body, "application/json"));
//! # }
//! ```
//!
//! # Continuing a page elsewhere
//!
//! A page counts its requests and holds a token. Store its state to go on in another process.
//!
//! ```
//! # use signer::{Page, Signer};
//! # fn example(signer: &Signer, page: Page) -> serde_json::Result<()> {
//! let stored = serde_json::to_string(page.state())?;
//! let page = signer.resume(serde_json::from_str(&stored)?);
//! # Ok(())
//! # }
//! ```
//!
//! # Live rooms
//!
//! Before SDK 5.3 there is no websocket signature, and this gives nothing.
//!
//! ```
//! # use signer::Page;
//! # fn example(page: &mut Page, websocket_url: &str) {
//! if let Some(signed) = page.sign_websocket(websocket_url) {
//!     // Connect to `signed.url`.
//! }
//! # }
//! ```
//!
//! # Login calls
//!
//! They carry one more header, and an id that is both a cookie and a parameter of the URL.
//!
//! ```
//! # use signer::{Page, Request, WEB_ID_COOKIE, web_id};
//! # fn example(page: &mut Page, login_url: &str, body: &[u8]) {
//! let id = web_id();
//! let cookie = format!("{WEB_ID_COOKIE}={id}");
//! let url = format!("{login_url}&verifyFp={id}&fp={id}");
//!
//! let mut signed = page.sign(Request::post(&url, body, "application/x-www-form-urlencoded"));
//! signed.headers.push(page.info_header());
//! # }
//! ```
//!
//! # Creative Center
//!
//! It signs in a way of its own, which needs neither a build nor a device.
//!
//! ```
//! # use signer::{CreativeCenter, Viewer};
//! # fn example(web_id: String, url: &str) {
//! let signed = CreativeCenter::new(Viewer::WebId(web_id)).sign(url);
//! # }
//! ```

mod base64;
mod bogus;
mod build;
mod creative_center;
mod device;
mod digest;
mod dynosaur;
mod fingerprint;
mod gnarly;
mod info;
mod legacy;
mod page;
mod proof;
mod recipe;
mod request;
mod runtime;
mod seal;
mod signer;
mod state;
mod url;
mod web_id;

pub use build::{Build, ExtraScript, Operand, Operation, Signing, Step};
pub use creative_center::{CreativeCenter, Viewer};
pub use device::{Device, EnvironmentChecks};
pub use page::Page;
pub use request::{FrontierSignature, Request, Signed};
pub use runtime::{Runtime, SystemRuntime};
pub use signer::Signer;
pub use state::{Interaction, PageState};
pub use web_id::{WEB_ID_COOKIE, web_id};
