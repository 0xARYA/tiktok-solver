/// A request as the page would make it.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub(crate) url: &'a str,
    pub(crate) body: &'a [u8],
    pub(crate) content_type: Option<&'a str>,
}

impl<'a> Request<'a> {
    pub fn get(url: &'a str) -> Self {
        Self {
            url,
            body: &[],
            content_type: None,
        }
    }

    /// SDK 5.0 signs a body by its type, and only JSON and forms.
    pub fn post(url: &'a str, body: &'a [u8], content_type: &'a str) -> Self {
        Self {
            url,
            body,
            content_type: Some(content_type),
        }
    }
}

/// A request ready to send. The signature covers all of it, and the body, so send them unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
}

/// Both signatures of a request to the push service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontierSignature {
    pub bogus: String,
    /// Made since SDK 5.3.
    pub gnarly: Option<String>,
}
