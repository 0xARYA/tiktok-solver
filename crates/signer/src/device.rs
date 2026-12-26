use serde::{Deserialize, Serialize};

/// One real browser as `harvest/device.js` read it. The same for every page it opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub user_agent: String,
    /// The data URL of the canvas the scripts draw.
    pub canvas: String,
    pub checks: EnvironmentChecks,
    /// The JSON the scripts make of the browser's properties, for `X-Mssdk-Info`.
    pub info: String,
}

/// What each of the scripts' environment checks answers in that browser.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentChecks {
    pub hooked: bool,
    pub incognito: bool,
    pub webdriver: bool,
    pub phantom: bool,
    pub node: bool,
    pub debugger: bool,
    pub foreign_dom: bool,
    pub local_page: bool,
    pub inconsistent: bool,
    pub undetected_driver: bool,
}
