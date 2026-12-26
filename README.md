# tiktok-solver

Signs TikTok web requests in Rust. Give it a URL and a browser fingerprint, and it returns the URL with the signatures
TikTok expects: `X-Dynosaur`, `X-Gnarly`, `X-Bogus` or `_signature`, depending on the site.

It supports the main site, live rooms, ads login, Seller Center and Shop. When TikTok ships a new release, the versions and
constants it signs with are read from the new script.

It also includes a decompiler for the JSVM obfuscation that TikTok currently uses.

## Usage

**1. Harvest a device.** Run [`harvest/device.js`](harvest/device.js) in a browser to collect the fp values you'll use to sign.

```rust
let device: Device = serde_json::from_str(&fs::read_to_string("device.json")?)?;
```

Send every request as that same browser, here with [`phantom`](https://github.com/bywayhq/phantom). In the snippets below
`fetch`/`post` are your own helpers that send a URL (POST also sends the headers and body); `token_of` reads the
`x-ms-token` response header:

```rust
let client = Client::browser("chrome-156-macos")?.cookies().build()?;
```

**2. Read TikTok's current release** from a page of the site you will call:

```rust
let page_url = "https://www.tiktok.com/explore";
let html = fetch(&client, page_url).await?.into_body();
let main_script = fetch(&client, main_script_url(&html)?).await?.into_body();

let settings = fetch(&client, &settings_url(&html, page_url)?).await?.into_body();
let settings = Settings::read(&settings)?;
let extra_script = fetch(&client, &settings.extra_script_url).await?.into_body();

let extra = ExtraSource { source: &extra_script, settings: &settings };
let build = extract_build(&main_script, Some(extra))?;
```

*Only the main site has the second script; for the others pass `None`.* With a synchronous downloader, one call does all of
the above: `let build = read_release(&html, page_url, download)?;`

**3. Sign your requests.** The library builds each request and hands you its URL, headers and body; you send it with your
own client. It never makes a request itself.

```rust
let signer = Signer::new(&build, device);
let mut page = signer.open(page_url);

// A real page first reports its browser to TikTok, which activates its token.
// There are up to three reports; send them all before anything else.
let target = report_target(&html)?;
while let Some(report) = page.report(&target) {
    let answer = post(&client, &report.url, &report.headers, report.body).await?;
    page.renew_token(token_of(&answer)?); // from the x-ms-token response header
}

// Now sign API calls. `api_url` needs every parameter the page itself would send.
let signed = page.sign(Request::get(api_url));
let answer = fetch(&client, &signed.url).await?;
page.renew_token(token_of(&answer)?);
```

Login and signup calls also need the `X-Mssdk-Info` header, which `page.info_header()` returns.

Keep `device` and `build` and reuse them. Repeat step 2 when a script's address changes, and once per region you send from,
since regions do run different releases.

`cargo doc -p signer --no-deps --open` has examples for the report, POST requests, live rooms, login calls and Creative Center.

## How TikTok signs

`webmssdk.js` adds tokens to the URL of each API call. If one is wrong, TikTok answers your request with a `200` and an empty body.

| Site | SDK | VM Arch | Tokens |
|---|---|---|---|
| Main site | 5.3.3 | register, in two scripts | `X-Dynosaur`, `X-Gnarly` |
| Ads login | 5.2.0 | register | `X-Bogus`, `X-Gnarly` |
| Seller Center | 5.1.0 | stack | `X-Bogus`, `X-Gnarly` |
| Shop, Partner Center | 5.0.0 | stack | `X-Bogus`, `_signature` |

### The VMs

TikTok compiles its signing code to bytecode and ships a small interpreter to run it. SDK 5.0 and 5.1 use a stack VM.
From 5.2 on it is a register VM, which the decompiler turns back into JavaScript:

```text
GETGLOBAL  r9, navigator
GETPROP    r7, r9, "userAgent"       =>       return hash(navigator.userAgent);
CALL       r8, r3(undefined, r7)
RET        r8
```

Two things make the bytecode hard to read:

- **The numbers change.** Every build gives its opcodes new ones: `{}` is 218 in one build of SDK 5.3.3 and 224 in another.
  The decompiler recognizes an opcode by what it does.
- **One opcode can do a lot.** Some do six steps at once, and some are a whole function. That is why there are 350 or more.

```sh
cargo run -p cli -- decompile webmssdk.js > out.js
```

### The tokens

All of them carry hashes of the query, body and user agent, the time, a canvas hash and the results of automation checks.
On top of that:

- **`_signature`** has the page's address.
- **`X-Bogus`** has whether the mouse and keyboard were used. It is encrypted with RC4.
- **`X-Gnarly`** has what `X-Bogus` has, plus the SDK version and how many requests the page made. It is encrypted with a
  variant of ChaCha.
- **`X-Dynosaur`** has all of the above, plus proof that the page loaded a second script. It uses the same cipher.

The automation checks look for WebDriver, replaced browser functions, an open debugger and Node. In Node, SDK 5.2 and 5.3
give no error. They sign with wrong values instead.

#### How they build on each other

On the main site, each token is added in turn and covers what came before it:

```text
?aid=1988&count=16     the request
&X-Dynosaur=…          covers the request
&msToken=…             issued by TikTok in an earlier response
&X-Gnarly=…            covers all of the above
```

Changing one parameter means signing again from the start. `X-Bogus` is still sent there, but it is always `1`.

#### How `X-Gnarly` is encrypted

```mermaid
flowchart LR
    fields["17 fields<br/>(SDK 5.3)"] --> shuffle["Shuffle<br/>by the page's seed"] --> cipher["Encrypt under<br/>a random key"]
    cipher --> splice["Insert the key<br/>into the result"] --> encode["Base64 with<br/>its own alphabet"]
```

It's a ChaCha cipher with other constants and 5 to 20 rounds, depending on the key. Where the key goes is worked out from
the sum of all the bytes, so everything needed to decrypt a token is in the token itself.

## License

[Apache-2.0](LICENSE).
