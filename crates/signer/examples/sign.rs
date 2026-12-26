//! Signs one URL and prints it: `cargo run -p signer --example sign -- <get|post|websocket> …`

use std::error::Error;

use serde::de::DeserializeOwned;
use signer::{Request, Signer};

const USAGE: &str =
    "usage: sign <get|post|websocket> <build.json> <device.json> <page url> <token> <url> [<content type>]
A post needs the content type, and its body on standard input.";

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [method, build, device, page_url, token, url, rest @ ..] = arguments.as_slice() else {
        return Err(USAGE.into());
    };

    let signer = Signer::new(&read(build)?, read(device)?);
    let mut page = signer.open(page_url);
    page.renew_token(token);

    let signed = match (method.as_str(), rest) {
        ("get", []) => page.sign(Request::get(url)),

        ("post", [content_type]) => {
            let body = std::io::read_to_string(std::io::stdin())?;
            page.sign(Request::post(url, body.as_bytes(), content_type))
        }

        ("websocket", []) => page
            .sign_websocket(url)
            .ok_or("this build cannot sign a websocket")?,
        _ => return Err(USAGE.into()),
    };

    println!("{}", signed.url);
    Ok(())
}

fn read<T: DeserializeOwned>(path: &str) -> Result<T, Box<dyn Error>> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}
