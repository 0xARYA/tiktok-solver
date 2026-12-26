//! Every saved script must decompile to JavaScript that parses.

use decompiler::{Program, Script};
use oxc::allocator::Allocator;

const SAMPLES: [&str; 5] = [
    "webmssdk-5.2.0.js",
    "webmssdk-5.3.3.js",
    "webmssdk-5.3.3-second-build.js",
    "webmssdk-5.3.4.js",
    "webmssdk_ex.js",
];

#[test]
#[ignore = "needs samples/"]
fn every_build_decompiles_to_a_script_that_parses() {
    std::thread::scope(|scope| {
        for name in SAMPLES {
            scope.spawn(move || assert_decompiles(name));
        }
    });
}

fn assert_decompiles(name: &str) {
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");
    let script = std::fs::read_to_string(format!("{samples}/{name}")).unwrap();
    let program = Program::read(&script)
        .and_then(|program| program.decompile())
        .unwrap_or_else(|error| panic!("{name}: {error}"));

    let allocator = Allocator::default();
    let parsed = Script::parse(&allocator, &program);
    assert!(
        parsed.is_ok(),
        "{name}: the decompiled program does not parse"
    );
}
