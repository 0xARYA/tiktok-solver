//! `X-Mssdk-Info`: the device's own description and the time, under XXTEA with a key sent in front.

use crate::base64::{self, URL_ALPHABET};
use crate::device::{Device, Graphics, Plugin};
use crate::json::{Json, number, object, value};
use crate::runtime::Runtime;

const LETTERS: &[u8; 62] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// The header for a page on this host.
pub fn header(device: &Device, host: &str, runtime: &mut impl Runtime) -> String {
    let now = runtime.unix_milliseconds();
    seal(describe(device, host, now).get(), runtime)
}

fn seal(info: &str, runtime: &mut impl Runtime) -> String {
    let key: [u8; 4] = std::array::from_fn(|_| LETTERS[usize::from(runtime.random_below(62))]);
    let sealed = encipher(info.as_bytes(), u32::from_le_bytes(key));

    String::from_iter(key.map(char::from)) + &base64::encode(&sealed, URL_ALPHABET)
}

/// A property by its value, or by whether there is any when it is an object or a function.
fn describe(device: &Device, host: &str, now: u64) -> Json {
    let has = |interface: &str| device.interfaces.contains(interface);
    let text_or_false = |text: &Option<String>| match text {
        Some(text) => value(text),
        None => value(&false),
    };
    let Device {
        navigator,
        window,
        graphics,
        ..
    } = device;

    object! {
        "navigator": object! {
            "appCodeName": navigator.app_code_name,
            "appName": navigator.app_name,
            "platform": navigator.platform,
            "product": navigator.product,
            "productSub": navigator.product_sub,
            "hardwareConcurrency": navigator.hardware_concurrency,
            "cpuClass": false,
            "maxTouchPoints": navigator.max_touch_points,
            "oscpu": text_or_false(&navigator.operating_system),
            "vendor": navigator.vendor,
            "vendorSub": navigator.vendor_sub,
            "doNotTrack": text_or_false(&navigator.do_not_track),
            "vibrate": has("navigator.vibrate"),
            "credentials": has("navigator.credentials"),
            "storage": has("navigator.storage"),
            "requestMediaKeySystemAccess": has("navigator.requestMediaKeySystemAccess"),
            "bluetooth": has("navigator.bluetooth"),
        },
        "window": object! {
            "Image": has("window.Image"),
            "innerHeight": window.page_height,
            "innerWidth": window.page_width,
            "screenX": window.left,
            "screenY": window.top,
            "isSecureContext": true,
            "devicePixelRatio": number(window.pixel_ratio),
            "toolbar": has("window.toolbar"),
            "locationbar": has("window.locationbar"),
            "ActiveXObject": false,
            "external": has("window.external"),
            "mozRTCPeerConnection": has("window.mozRTCPeerConnection"),
            "postMessage": has("window.postMessage"),
            "webkitRequestAnimationFrame": has("window.webkitRequestAnimationFrame"),
            "BluetoothUUID": has("window.BluetoothUUID"),
            "netscape": has("window.netscape"),
        },
        "document": object! {
            "characterSet": "UTF-8",
            "compatMode": "CSS1Compat",
            "documentMode": false,
            "layers": false,
            "images": true,
            "location": host,
        },
        "webgl": graphics.describe(value(&graphics.antialias)),
        "gpu": format!("{}/{}", graphics.vendor, graphics.renderer),
        "plugins": describe_plugins(&device.plugins),
        "timestamp": now,
    }
}

fn describe_plugins(plugins: &[Plugin]) -> String {
    let described: Vec<String> = plugins
        .iter()
        .take(5)
        .map(|plugin| {
            let types = plugin.media_types.iter().map(|media| media.name.as_str());
            format!("{}{}", plugin.name, plugin.file_name) + &String::from_iter(types)
        })
        .collect();

    described.join("##").chars().take(1024).collect()
}

impl Graphics {
    /// As both the header and the device report have it, but for how they put `antialias`.
    pub fn describe(&self, antialias: Json) -> Json {
        object! {
            "supportedExtensions": self.extensions,
            "antialias": antialias,
            "blueBits": self.blue_bits,
            "depthBits": self.depth_bits,
            "greenBits": self.green_bits,
            "maxAnisotropy": self.max_anisotropy,
            "maxCombinedTextureImageUnits": self.max_combined_texture_image_units,
            "maxCubeMapTextureSize": self.max_cube_map_texture_size,
            "maxFragmentUniformVectors": self.max_fragment_uniform_vectors,
            "maxRenderbufferSize": self.max_renderbuffer_size,
            "maxTextureImageUnits": self.max_texture_image_units,
            "maxTextureSize": self.max_texture_size,
            "maxVaryingVectors": self.max_varying_vectors,
            "maxVertexAttribs": self.max_vertex_attributes,
            "maxVertexTextureImageUnits": self.max_vertex_texture_image_units,
            "maxVertexUniformVectors": self.max_vertex_uniform_vectors,
            "shadingLanguageVersion": self.shading_language_version,
            "stencilBits": self.stencil_bits,
            "version": self.version,
            "vendor": self.vendor,
            "renderer": self.renderer,
        }
    }
}

/// XXTEA with a one-word key, over the text and its length.
fn encipher(plain: &[u8], key: u32) -> Vec<u8> {
    let mut words: Vec<u32> = plain
        .chunks(4)
        .map(|chunk| {
            let bytes = std::array::from_fn(|index| chunk.get(index).copied().unwrap_or(0));
            u32::from_le_bytes(bytes)
        })
        .collect();
    words.push(plain.len() as u32);

    let count = words.len();
    let mut sum = 0_u32;
    let mut previous = words[count - 1];
    for _ in 0..6 + 52 / count {
        sum = sum.wrapping_add(0x9e37_79b9);

        for position in 0..count {
            let next = words[(position + 1) % count];
            let uses_key = position as u32 & 3 == sum >> 2 & 3;
            let key = if uses_key { key } else { 0 };

            let shifted = (previous >> 5 ^ next << 2).wrapping_add(next >> 3 ^ previous << 4);
            let mixed = shifted ^ (sum ^ next).wrapping_add(key ^ previous);

            words[position] = words[position].wrapping_add(mixed);
            previous = words[position];
        }
    }

    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Recording {
        pages: Vec<Page>,
    }

    #[derive(Deserialize)]
    struct Page {
        device: Recorded,
        now: u64,
        random: Vec<u32>,
        info_header: String,
    }

    #[derive(Deserialize)]
    struct Recorded {
        info: String,
    }

    struct Drawn(Vec<u32>);

    impl Runtime for Drawn {
        fn unix_milliseconds(&mut self) -> u64 {
            0
        }

        fn random(&mut self) -> u32 {
            self.0.remove(0)
        }
    }

    #[test]
    fn seals_as_the_original_script() {
        let recording = include_str!("../tests/signatures/recordings/5.3.3.json");
        let recording: Recording = serde_json::from_str(recording).unwrap();

        for page in recording.pages {
            let members = page.device.info.strip_suffix('}').unwrap();
            let info = format!("{members},\"timestamp\":{}}}", page.now);
            // The header was the last thing the page made, and its key takes four numbers.
            let key = page.random[page.random.len() - 4..].to_vec();
            assert_eq!(seal(&info, &mut Drawn(key)), page.info_header);
        }
    }

    /// Builds the whole description from a full device, the way the original script does. The pair was
    /// captured together from one browser: the device, and the header that browser's SDK sent, decrypted.
    #[test]
    #[ignore = "needs samples/captured"]
    fn describes_a_full_device_like_the_original_script() {
        #[derive(Deserialize)]
        struct Pair {
            host: String,
            device: Device,
            plaintext: String,
            timestamp: u64,
        }

        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../samples/captured/info-pair.json"
        );
        let pair: Pair = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            describe(&pair.device, &pair.host, pair.timestamp).get(),
            pair.plaintext
        );
    }
}
