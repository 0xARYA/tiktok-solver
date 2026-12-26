//! Creative Center's `creative_radar_api` checks a scheme of its own: a keyed digest of the viewer and the time.

use crate::digest::{hex, md5};
use crate::request::Signed;
use crate::runtime::{Runtime, SystemRuntime};

/// Written into the page's script. Requests get `40101 no permission` if it is wrong.
const SECRET: &str = "A7B&9z#1G6$2K@8M!3";

pub enum Viewer {
    /// The web id of a logged-in user.
    WebId(String),
    /// The id the page made up for a visitor.
    Anonymous(String),
}

/// Signs as one viewer of Creative Center.
pub struct CreativeCenter {
    viewer: Viewer,
}

impl CreativeCenter {
    pub fn new(viewer: Viewer) -> Self {
        Self { viewer }
    }

    /// The headers in the order the page sets them. The URL stays as it is.
    pub fn sign(&self, url: &str) -> Signed {
        self.sign_at(SystemRuntime.unix_seconds(), url)
    }

    fn sign_at(&self, unix_seconds: u32, url: &str) -> Signed {
        let (name, viewer) = match &self.viewer {
            Viewer::WebId(id) => ("web-id", id),
            Viewer::Anonymous(id) => ("anonymous-user-id", id),
        };

        Signed {
            url: url.into(),
            headers: vec![
                (name, viewer.clone()),
                ("timestamp", unix_seconds.to_string()),
                ("user-sign", user_sign(viewer, unix_seconds)),
            ],
        }
    }
}

/// The first half of the digest XORed onto the second.
fn user_sign(viewer: &str, unix_seconds: u32) -> String {
    let digest = md5(format!("{SECRET}-{viewer}-{unix_seconds}").as_bytes());
    let (front, back) = digest.split_at(8);
    let folded: Vec<u8> = front
        .iter()
        .zip(back)
        .map(|(front, back)| front ^ back)
        .collect();

    hex(&folded)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headers a real Creative Center page sent.
    #[test]
    fn matches_real_headers() {
        let viewer = Viewer::WebId("7723486640669492737".into());
        let creative_center = CreativeCenter::new(viewer);

        let signed = creative_center.sign_at(1_798_264_751, "https://ads.tiktok.com/");
        let expected = [
            ("web-id", "7723486640669492737"),
            ("timestamp", "1798264751"),
            ("user-sign", "12efc2d85a6b1ea4"),
        ];
        assert_eq!(
            signed.headers,
            expected.map(|(name, value)| (name, value.into()))
        );
    }
}
