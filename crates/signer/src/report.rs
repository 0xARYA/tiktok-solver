//! The device report: all the scripts find out about the browser, which a page sends before anything else.
//! Most answers are numbers: 1 is yes and 2 is no, unless said otherwise.

use crate::build::Build;
use crate::device::{Battery, Device, Globals, Input, Locale, Navigator, Screen, Window};
use crate::fingerprint::canvas_hash;
use crate::json::{Json, number, object, value};
use crate::runtime::Runtime;
use crate::seal::seal_report;
use crate::state::PageState;

pub const CONTENT_TYPE: &str = "text/plain;charset=UTF-8";

const MAIN_SITE: u32 = 1988;
/// The main site, and the login it embeds.
const APPS: [u32; 2] = [MAIN_SITE, 368_462];

/// The scripts wait this long for a network address before they send what they collected.
const COLLECTED_MILLISECONDS_AGO: u64 = 520;

/// In the order of their bits.
const FONTS: [&str; 29] = [
    "Trebuchet MS",
    "Wingdings",
    "Sylfaen",
    "Segoe UI",
    "Constantia",
    "SimSun-ExtB",
    "MT Extra",
    "Gulim",
    "Leelawadee",
    "Tunga",
    "Meiryo",
    "Vrinda",
    "CordiaUPC",
    "Aparajita",
    "IrisUPC",
    "Palatino",
    "Colonna MT",
    "Playbill",
    "Jokerman",
    "Parchment",
    "MS Outlook",
    "Tw Cen MT",
    "OPTIMA",
    "Futura",
    "AVENIR",
    "Arial Hebrew",
    "Savoye LET",
    "Castellar",
    "MYRIAD PRO",
];

/// Audio formats and the codecs asked for each, in order.
const AUDIO_CODECS: [(&str, &[&str]); 23] = [
    ("aac", &["", "aac"]),
    ("flac", &["", "flac"]),
    (
        "mp4",
        &[
            "",
            "mp4a.40",
            "mp4a.40.2",
            "mp4a.40.4",
            "mp4a.40.5",
            "mp4a.40.29",
            "mp4a.6B",
            "Opus",
            "flac",
        ],
    ),
    ("mpeg", &["", "mp3"]),
    ("ogg", &["", "vorbis"]),
    ("opus", &["", "opus"]),
    ("wave", &["0", "1"]),
    ("wav", &["", "1"]),
    ("webm", &["", "vorbis", "opus"]),
    ("3gpp", &["", "amr"]),
    ("3gpp2", &["", "amr-wb"]),
    ("ac3", &["", "ac-3"]),
    ("amr", &["", "amr-nb"]),
    ("aiff", &["", "pcm"]),
    ("basic", &["", "1"]),
    ("midi", &["", "midi"]),
    ("mod", &["", "mod"]),
    ("mp2", &["", "mp2"]),
    ("x-aiff", &["", "pcm"]),
    ("x-flac", &["", "flac"]),
    ("x-wav", &["", "1"]),
    ("x-ms-wma", &["", "wma"]),
    ("x-pn-wav", &["2"]),
];

const PERMISSIONS: [&str; 20] = [
    "geolocation",
    "notifications",
    "push",
    "midi",
    "camera",
    "microphone",
    "speaker",
    "device-info",
    "background-sync",
    "bluetooth",
    "persistent-storage",
    "ambient-light-sensor",
    "accelerometer",
    "gyroscope",
    "magnetometer",
    "clipboard",
    "accessibility-events",
    "clipboard-read",
    "clipboard-write",
    "payment-handler",
];

/// Where a page sends its report, and as which visitor.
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

/// The body of a page's report.
pub fn body(
    device: &Device,
    build: &Build,
    state: &PageState,
    visitor_id: &str,
    runtime: &mut impl Runtime,
) -> String {
    let now = runtime.unix_milliseconds();
    let loading = Loading::draw(now - COLLECTED_MILLISECONDS_AGO, runtime);
    let report = describe(device, build, state, visitor_id, &loading);
    let sealed = seal_report(report.get().as_bytes(), runtime);

    let body = object! {
        "magic": 538_969_122,
        "version": 1,
        "dataType": 8,
        "strData": sealed,
        "tspFromClient": now,
    };
    body.get().into()
}

/// When the page did what: `collected` in Unix time, the rest in milliseconds since the page opened.
struct Loading {
    collected: u64,
    started: u64,
    settings_requested: u64,
    settings_received: u64,
    reported: u64,
}

impl Loading {
    fn draw(collected: u64, runtime: &mut impl Runtime) -> Self {
        let mut up_to = |limit: u32| u64::from(runtime.random() % limit);
        let started = 3 + up_to(6);
        let settings_requested = 200 + up_to(900);
        let settings_received = settings_requested + 150 + up_to(1500);

        Self {
            collected,
            started,
            settings_requested,
            settings_received,
            reported: settings_received + 1000 + up_to(4000),
        }
    }
}

fn describe(
    device: &Device,
    build: &Build,
    state: &PageState,
    visitor_id: &str,
    loading: &Loading,
) -> Json {
    let page_url = format!("https://{}", state.location);
    let files: Vec<String> = device
        .plugins
        .iter()
        .flat_map(|plugin| {
            plugin
                .media_types
                .iter()
                .map(|media| format!("{}|{}|{}", plugin.file_name, media.name, media.suffixes))
        })
        .collect();

    object! {
        "tokenList": [(); 0],
        "navigator": describe_navigator(device),
        "wID": describe_identity(device, build, state, loading),
        "window": describe_window(device, &page_url),
        "webgl": device.graphics.describe(yes_or_no(device.graphics.antialias)),
        "document": object! {
            "characterSet": "UTF-8",
            "compatMode": "CSS1Compat",
            "documentMode": "undefined",
            "URL": page_url,
            "layers": kind::UNDEFINED,
            "all": 12,
            "images": kind::OBJECT,
        },
        "screen": describe_screen(&device.screen, &device.window),
        "plugins": object! { "plugin": files, "pv": "0", "proto": 1 },
        "custom": object! {},
        "canvasIntegrity": describe_canvas(&device.canvas.report_drawing),
        "mediaQuery": describe_media(&device.window, &device.input, &device.screen),
        "battery": describe_battery(device.battery.as_ref()),
        "msgMeta": object! {
            "msgType": 1,
            "msgSrcProp": 1,
            "msgProtocol": 1,
            "aid": MAIN_SITE,
            "aidList": APPS,
        },
        "customInit": object! { "ttwid": visitor_id },
    }
}

fn describe_navigator(device: &Device) -> Json {
    let Device {
        navigator,
        input,
        user_agent,
        ..
    } = device;
    let interface = |name: &str, kind: u32| device.kind_of(&format!("navigator.{name}"), kind);
    let undefined = "undefined";
    let text = |text: &Option<String>| text.clone().unwrap_or(undefined.into());
    let device_memory = navigator
        .device_memory
        .map(|gigabytes| gigabytes.to_string());
    let has_pdf_viewer = navigator.has_pdf_viewer.map(|has| has.to_string());

    object! {
        "appCodeName": navigator.app_code_name,
        "appMinorVersion": undefined,
        "appName": navigator.app_name,
        "appVersion": navigator.app_version,
        "buildID": text(&navigator.build_id),
        "doNotTrack": navigator.do_not_track.as_deref().unwrap_or("null"),
        "msDoNotTrack": undefined,
        "oscpu": text(&navigator.operating_system),
        "platform": navigator.platform,
        "product": navigator.product,
        "productSub": navigator.product_sub,
        "cpuClass": undefined,
        "vendor": navigator.vendor,
        "vendorSub": navigator.vendor_sub,
        "deviceMemory": text(&device_memory),
        "language": navigator.language(),
        "systemLanguage": undefined,
        "userLanguage": undefined,
        "webdriver": device.checks.webdriver.to_string(),
        "userAgent": user_agent,
        "pdfViewerEnabled": text(&has_pdf_viewer),
        "hardwareConcurrency": navigator.hardware_concurrency,
        "maxTouchPoints": navigator.max_touch_points,
        "cookieEnabled": 1,
        "vibrate": interface("vibrate", kind::FUNCTION),
        "credentials": interface("credentials", kind::OBJECT),
        "storage": interface("storage", kind::OBJECT),
        "requestMediaKeySystemAccess": interface("requestMediaKeySystemAccess", kind::FUNCTION),
        "bluetooth": interface("bluetooth", kind::OBJECT),
        "languages": navigator.languages.join(","),
        "online": "true",
        "touchEvent": yes_or_no(input.has_touch_events),
        "touchstart": yes_or_no(input.has_touch_handlers),
    }
}

fn describe_identity(device: &Device, build: &Build, state: &PageState, loading: &Loading) -> Json {
    let Locale {
        name,
        calendar,
        numbering_system,
        time_zone,
        utc_offset_hours,
    } = &device.locale;
    // What `parseInt` makes of a number too large for it.
    let misread = 1.1459861526630101e+23;
    let notifications = device.permissions.get("notifications");

    object! {
        "nativeLength": device.globals.eval_length,
        "nativeName": 2,
        "jsFontsList": fonts(device),
        "syntaxError": "-1",
        "timestamp": loading.collected.to_string(),
        "timezone": utc_offset_hours,
        "timings": object! {
            "coreInitMs": loading.started,
            "resourceRequestMs": loading.settings_requested,
            "resourceResponseMs": loading.settings_received,
            "exScriptLoadedMs": -1,
            "coreDeviceReportMs": loading.reported,
            "exInitMs": -1,
            "exDeviceReportMs": -1,
        },
        "canvas": canvas_hash(&device.canvas.signature_drawing).to_string(),
        "jsv": "",
        "browserType": browser_type(device),
        "iframe": 2,
        "pppt": 2,
        "rtt": 2,
        "sdkVersion": build.sdk_version,
        "scmVersion": build.scm_version,
        "aid": MAIN_SITE,
        "msgType": 1,
        "privacyMode": 514,
        "aidList": APPS,
        "aN": "1111111",
        "seq": [1, 1],
        "propLength": describe_names(&device.globals),
        "objProx": "11111111111111111",
        "sri": 1,
        "dups": 1,
        "hl": 2,
        "tz": time_zone,
        "tzS": numbering_system,
        "tzC": calendar,
        "tzL": name,
        "iframeInfo": describe_frames(device),
        "bb": object! {
            "a": device.globals.position_of("Gyroscope"),
            "b": device.globals.position_of("GPU"),
            "c": 1,
        },
        "aFP": canvas_hash(&audio_support(device)).to_string(),
        "intP": number(misread),
        "intPS": number(misread).get(),
        "deb": 1,
        "ecdp": 1,
        "dFP": describe_elements(),
        "vid": describe_video(loading.collected - loading.reported + loading.settings_requested),
        "reqM": object! {
            "totalXHRRequests": state.total_requests,
            "totalFetchRequests": 0,
            "interceptedXHRRequests": 0,
            "interceptedFetchRequests": 0,
        },
        "nap": permissions(device),
        "permState": notifications.map_or("", String::as_str),
        "rtcIP": "",
        "index": 2,
    }
}

fn fonts(device: &Device) -> String {
    let bits = FONTS
        .iter()
        .enumerate()
        .filter(|(_, font)| device.fonts.contains(**font))
        .fold(0_u32, |bits, (index, _)| bits | 1 << index);
    format!("{bits:x}")
}

/// A digit for every codec: 3 for `probably`, 2 for `maybe` and 1 for no.
fn audio_support(device: &Device) -> String {
    AUDIO_CODECS
        .iter()
        .flat_map(|(format, codecs)| codecs.iter().map(move |codec| (format, codec)))
        .map(|(format, codec)| {
            let audio_type = if codec.is_empty() {
                format!("audio/{format}")
            } else {
                format!("audio/{format}; codecs=\"{codec}\"")
            };

            match device.audio_types.get(&audio_type).map(String::as_str) {
                Some("probably") => '3',
                Some("maybe") => '2',
                _ => '1',
            }
        })
        .collect()
}

fn permissions(device: &Device) -> String {
    PERMISSIONS
        .iter()
        .map(
            |name| match device.permissions.get(*name).map(String::as_str) {
                Some("denied") => '0',
                Some("prompt") => '1',
                Some("granted") => '2',
                Some("invalid") => '4',
                _ => '3',
            },
        )
        .collect()
}

/// A bit for every browser it could be.
fn browser_type(device: &Device) -> u32 {
    let has = |interface: &str| device.interfaces.contains(interface);
    let is_opera = device.user_agent.contains(" OPR/");
    let is_safari = has("window.ApplePaySession");

    [
        (1, is_opera),
        (2, has("window.InstallTrigger")),
        (4, has("window.StyleMedia")),
        (16, has("window.chrome") && !is_opera),
        (32, is_safari && device.user_agent.contains("CriOS")),
        (64, is_safari),
    ]
    .into_iter()
    .filter(|(_, is_it)| *is_it)
    .map(|(bit, _)| bit)
    .sum()
}

/// The page's own names, then those of a frame in it, then those of a frame deeper down.
fn describe_names(globals: &Globals) -> Json {
    const ADDED_BY_THE_PAGE: u32 = 47;
    const FUNCTIONS_ADDED_BY_THE_PAGE: u32 = 11;
    const FUNCTIONS_REPLACED_BY_THE_PAGE: u32 = 3;
    let names = globals.names.len() as u32;
    let functions = globals.functions;

    object! {
        "a": names + ADDED_BY_THE_PAGE,
        "b": names,
        "c": functions.saturating_sub(FUNCTIONS_REPLACED_BY_THE_PAGE),
        "d": FUNCTIONS_ADDED_BY_THE_PAGE,
        "e": functions,
        "f": 0,
        "g": names,
        "h": functions,
        "i": 0,
    }
}

/// What a frame in the page says of the browser, and a frame deeper down again.
fn describe_frames(device: &Device) -> Json {
    let navigator = object! {
        "uA": device.user_agent,
        "platform": device.navigator.platform,
        "hC": device.navigator.hardware_concurrency,
        "lang": device.navigator.language(),
        "wd": device.checks.webdriver.to_string(),
    };
    let screen = object! {
        "aH": device.screen.available_height,
        "aW": device.screen.available_width,
        "h": device.screen.height,
        "w": device.screen.width,
        "pD": device.screen.pixel_depth,
    };

    object! {
        "iFrameNP": navigator,
        "iFrameSP": screen,
        "propHash": device.globals.hash_names(),
        "pNP": navigator,
        "pSP": screen,
    }
}

/// The elements of the explore page while it loads, then its greatest and median depth and its size.
fn describe_elements() -> Json {
    object! {
        "html": 1,
        "head": 1,
        "meta": 4,
        "title": 1,
        "script": 81,
        "style": 8,
        "link": 82,
        "body": 1,
        "svg": 1,
        "div": 39,
        "video": 1,
        "mxD": 6,
        "mdD": 3,
        "tE": 220,
        "oT": [(); 0],
    }
}

/// The page's one video, before it has loaded anything.
fn describe_video(seen: u64) -> Json {
    object! {
        "ts": seen,
        "ap": 0,
        "b": "-1",
        "cT": "0",
        "dM": 0,
        "dur": "-1",
        "nS": 2,
        "pd": 1,
        "pR": "1",
        "pl": "-1",
        "err": "No Error",
        "rS": 0,
        "sk": "-1",
        "vol": "1",
        "cnt": 1,
    }
}

fn describe_window(device: &Device, page_url: &str) -> Json {
    let interface = |name: &str, kind: u32| device.kind_of(&format!("window.{name}"), kind);
    let pixel_ratio = device.window.pixel_ratio;

    object! {
        "devicePixelRatio": pixel_ratio as u32,
        "Image": interface("Image", kind::FUNCTION),
        "isSecureContext": 1,
        "ActiveXObject": kind::UNDEFINED,
        "toolbar": interface("toolbar", kind::OBJECT),
        "locationbar": interface("locationbar", kind::OBJECT),
        "external": interface("external", kind::OBJECT),
        "mozRTCPeerConnection": interface("mozRTCPeerConnection", kind::FUNCTION),
        "postMessage": interface("postMessage", kind::FUNCTION),
        "webkitRequestAnimationFrame": interface("webkitRequestAnimationFrame", kind::FUNCTION),
        "BluetoothUUID": interface("BluetoothUUID", kind::FUNCTION),
        "netscape": interface("netscape", kind::OBJECT),
        "localStorage": interface("localStorage", kind::OBJECT),
        "sessionStorage": interface("sessionStorage", kind::OBJECT),
        "indexedDB": interface("indexedDB", kind::OBJECT),
        "devicePixelRatioFloat": number(pixel_ratio),
        "location": page_url,
    }
}

fn describe_screen(screen: &Screen, window: &Window) -> Json {
    object! {
        "innerWidth": window.page_width,
        "innerHeight": window.page_height,
        "outerWidth": window.width,
        "outerHeight": window.height,
        "screenX": window.left,
        "screenY": window.top,
        "pageXOffset": 0,
        "pageYOffset": 0,
        "availWidth": screen.available_width,
        "availHeight": screen.available_height,
        "sizeWidth": screen.width,
        "sizeHeight": screen.height,
        "clientWidth": window.body_width,
        "clientHeight": window.body_height,
        "colorDepth": screen.color_depth,
        "pixelDepth": screen.pixel_depth,
        "focus": 1,
        "hidden": 2,
        "visibilityState": "visible",
        "location": 1,
        "menubar": 1,
        "scrollbar": 0,
        "orientation": screen.orientation,
    }
}

/// The drawing made twice, and whether both came out the same.
fn describe_canvas(drawing: &str) -> Json {
    let hash = canvas_hash(drawing).to_string();
    object! { "a": 1, "b": 1, "c": 1, "d": [&hash, &hash], "e": 1 }
}

/// What the scripts learn of the screen by trying media queries.
fn describe_media(window: &Window, input: &Input, screen: &Screen) -> Json {
    let is_landscape = screen.orientation.starts_with("landscape");

    object! {
        "dppx": number(window.pixel_ratio),
        "orientation": if is_landscape { "landscape" } else { "portrait" },
        "hover": if input.can_hover { "hover" } else { "none" },
        "anyPointer": input.pointer,
        "maxHeight": window.page_height,
        "maxWidth": window.page_width,
        "dpi": (window.pixel_ratio * 96.0).round() as u32,
    }
}

fn describe_battery(battery: Option<&Battery>) -> Json {
    let Some(battery) = battery else {
        return object! {};
    };
    let seconds = |seconds: Option<u32>| match seconds {
        Some(seconds) => seconds.to_string(),
        None => "Infinity".into(),
    };

    object! {
        "charging": yes_or_no(battery.is_charging),
        "level": battery.percent,
        "chargingTime": seconds(battery.seconds_to_full),
        "dischargingTime": seconds(battery.seconds_to_empty),
    }
}

/// What the scripts call the kinds of values they look at.
mod kind {
    pub const FUNCTION: u32 = 3;
    pub const UNDEFINED: u32 = 4;
    pub const OBJECT: u32 = 99;
}

impl Device {
    /// The kind of an interface, if the browser has it.
    fn kind_of(&self, interface: &str, kind: u32) -> u32 {
        if self.interfaces.contains(interface) {
            kind
        } else {
            kind::UNDEFINED
        }
    }
}

impl Globals {
    fn position_of(&self, name: &str) -> i64 {
        let mut names = self.names.iter();
        names
            .position(|known| known == name)
            .map_or(-1, |index| index as i64)
    }

    /// JavaScript's `hash = (hash << 5) - hash + code`, which shifts 32 bits but never cuts the hash down to them.
    fn hash_names(&self) -> String {
        let codes = self.names.iter().flat_map(|name| name.encode_utf16());
        let hash = codes.fold(0xdead_beef_i64, |hash, code| {
            i64::from((hash as i32) << 5) - hash + i64::from(code)
        });
        hash.to_string()
    }
}

impl Navigator {
    fn language(&self) -> &str {
        self.languages.first().map_or("", String::as_str)
    }
}

fn yes_or_no(answer: bool) -> Json {
    value(&if answer { 1 } else { 2 })
}
