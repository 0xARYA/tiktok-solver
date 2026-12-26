use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// One real browser as `harvest/device.js` read it. The same for every page it opens.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub user_agent: String,
    pub canvas: Canvas,
    pub checks: EnvironmentChecks,
    pub navigator: Navigator,
    pub screen: Screen,
    pub window: Window,
    pub input: Input,
    pub graphics: Graphics,
    pub globals: Globals,
    /// Of the interfaces the scripts look for, those the browser has, such as `navigator.vibrate`.
    pub interfaces: BTreeSet<String>,
    pub plugins: Vec<Plugin>,
    /// Of the fonts the scripts look for, those installed.
    pub fonts: BTreeSet<String>,
    /// What `canPlayType` answers for each audio type the scripts ask about.
    pub audio_types: BTreeMap<String, String>,
    /// The state of each permission the scripts ask about, or `invalid` or `failed` if it has none.
    pub permissions: BTreeMap<String, String>,
    pub locale: Locale,
    pub battery: Option<Battery>,
}

/// Data URLs of the two drawings the scripts make.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Canvas {
    pub signature_drawing: String,
    pub report_drawing: String,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Navigator {
    pub app_code_name: String,
    pub app_name: String,
    pub app_version: String,
    pub build_id: Option<String>,
    pub do_not_track: Option<String>,
    pub operating_system: Option<String>,
    pub platform: String,
    pub product: String,
    pub product_sub: String,
    pub vendor: String,
    pub vendor_sub: String,
    pub device_memory: Option<f64>,
    pub hardware_concurrency: u32,
    pub max_touch_points: u32,
    pub languages: Vec<String>,
    pub has_pdf_viewer: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub available_width: u32,
    pub available_height: u32,
    pub color_depth: u32,
    pub pixel_depth: u32,
    pub orientation: String,
}

/// The browser's window. The page is what is inside it, the body what the page fills.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub page_width: u32,
    pub page_height: u32,
    pub body_width: u32,
    pub body_height: u32,
    pub pixel_ratio: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub can_hover: bool,
    /// The most exact pointer: `fine`, `coarse` or `none`.
    pub pointer: String,
    pub has_touch_events: bool,
    pub has_touch_handlers: bool,
}

/// What WebGL says of the graphics card.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Graphics {
    pub vendor: String,
    pub renderer: String,
    pub version: String,
    pub shading_language_version: String,
    pub extensions: Vec<String>,
    pub antialias: bool,
    pub blue_bits: u32,
    pub green_bits: u32,
    pub depth_bits: u32,
    pub stencil_bits: u32,
    pub max_anisotropy: Option<u32>,
    pub max_combined_texture_image_units: u32,
    pub max_cube_map_texture_size: u32,
    pub max_fragment_uniform_vectors: u32,
    pub max_renderbuffer_size: u32,
    pub max_texture_image_units: u32,
    pub max_texture_size: u32,
    pub max_varying_vectors: u32,
    pub max_vertex_attributes: u32,
    pub max_vertex_texture_image_units: u32,
    pub max_vertex_uniform_vectors: u32,
}

/// What an empty page finds in its global object.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Globals {
    pub names: Vec<String>,
    /// How many of them are functions, all native.
    pub functions: u32,
    /// How long the source of the native `eval` is.
    pub eval_length: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plugin {
    pub name: String,
    pub file_name: String,
    pub media_types: Vec<MediaType>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaType {
    pub name: String,
    pub suffixes: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locale {
    pub name: String,
    pub calendar: String,
    pub numbering_system: String,
    pub time_zone: String,
    pub utc_offset_hours: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery {
    pub is_charging: bool,
    pub percent: u32,
    /// Nothing while it is not charging.
    pub seconds_to_full: Option<u32>,
    /// Nothing while it is not in use.
    pub seconds_to_empty: Option<u32>,
}
