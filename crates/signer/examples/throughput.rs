//! Measures how fast requests are signed, on one core and on all:
//! `cargo run --release -p signer --example throughput -- <build.json> <device.json>`

use std::error::Error;
use std::hint::black_box;
use std::time::Instant;

use signer::{Request, Signer};

const COUNT: u32 = 100_000;
const URL: &str =
    "https://www.tiktok.com/api/post/item_list/?aid=1988&secUid=MS4wLjABAAAA&count=16";

fn main() -> Result<(), Box<dyn Error>> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [build, device] = paths.as_slice() else {
        return Err("usage: throughput <build.json> <device.json>".into());
    };

    let build = serde_json::from_str(&std::fs::read_to_string(build)?)?;
    let device = serde_json::from_str(&std::fs::read_to_string(device)?)?;
    let signer = Signer::new(&build, device);

    measure(&signer, 1);
    measure(&signer, std::thread::available_parallelism()?.get() as u32);
    Ok(())
}

fn measure(signer: &Signer, threads: u32) {
    let started = Instant::now();

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut page = signer.open("https://www.tiktok.com/explore");
                for _ in 0..COUNT {
                    black_box(page.sign(Request::get(URL)));
                }
            });
        }
    });

    let rate = f64::from(COUNT * threads) / started.elapsed().as_secs_f64();
    println!("{threads} threads: {rate:.0} signatures per second");
}
