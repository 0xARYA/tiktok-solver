//! Decoding checks over every saved script: instructions must tile the bytecode exactly.

use super::{Disassembly, disassemble, listing};
use crate::deobfuscate::deobfuscate;
use crate::extract::{Width, extract};
use crate::lift::{Machine, lift};

const SAMPLES: [&str; 5] = [
    "webmssdk-5.2.0.js",
    "webmssdk-5.3.3.js",
    "webmssdk-5.3.3-second-build.js",
    "webmssdk-5.3.4.js",
    "webmssdk_ex.js",
];

fn load(file: &str) -> Machine {
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples");
    let source = std::fs::read_to_string(format!("{samples}/{file}")).unwrap();
    let source = deobfuscate(&source).unwrap();
    lift(extract(&source).unwrap())
}

fn is_exact_tiling(disassembly: &Disassembly) -> bool {
    disassembly.failures.is_empty()
        && disassembly.overlaps().is_empty()
        && disassembly.covered_bytes() == disassembly.bytecode_bytes
}

#[test]
#[ignore = "needs samples/"]
fn instructions_tile_the_bytecode_of_every_build() {
    for name in SAMPLES {
        let machine = load(name);
        let problems: Vec<_> = machine
            .handlers
            .iter()
            .filter_map(|handler| handler.problem.as_ref())
            .collect();
        assert!(problems.is_empty(), "{name}: {problems:?}");

        let disassembly = disassemble(&machine);
        let summary = disassembly.summary();
        assert!(is_exact_tiling(&disassembly), "{name}: {summary}");
    }
}

/// The tiling check has to fail when a decoded field is wrong, or it proves nothing.
#[test]
#[ignore = "needs samples/"]
fn a_wrong_operand_width_breaks_the_tiling() {
    let mut machine = load("webmssdk-5.3.3.js");
    let handler = machine
        .handlers
        .iter_mut()
        .find(|handler| handler.operands.first() == Some(&Width::U16))
        .expect("a handler with operands");

    handler.operands[0] = Width::U8;
    assert!(!is_exact_tiling(&disassemble(&machine)));
}

/// Each build is lifted on its own, from differently named and numbered handlers.
/// Builds of one SDK must still list the same operations, apart from their version string.
#[test]
#[ignore = "needs samples/"]
fn builds_of_one_sdk_list_the_same_operations() {
    let (first, second) = (
        code("webmssdk-5.3.3.js"),
        code("webmssdk-5.3.3-second-build.js"),
    );
    assert_eq!(first.len(), second.len());

    let differing: Vec<_> = first
        .iter()
        .zip(&second)
        .filter(|(first, second)| first != second)
        .collect();
    assert!(
        differing.iter().all(|(line, _)| line.contains("1.0.0.422")),
        "{differing:?}"
    );
}

/// The listing's lines of code, without the numbers of native handlers.
fn code(file: &str) -> Vec<String> {
    let machine = load(file);
    let listing = listing(&machine, &disassemble(&machine));
    listing
        .lines()
        .take_while(|line| !line.starts_with("; native handlers"))
        .map(|line| line.split("native_").next().unwrap_or(line).to_string())
        .collect()
}

/// The extra bundle hands the main one its proof function and constants through a page event.
#[test]
#[ignore = "needs samples/"]
fn the_extra_bundle_lists_what_it_announces() {
    let machine = load("webmssdk_ex.js");
    let listing = listing(&machine, &disassemble(&machine));

    for announced in [
        r#""computeExProof", r104"#,
        r#""exBundleSeed", 9896"#,
        r#""exScmVersion", "1.0.0.3085""#,
        r#""x9-steeze""#,
    ] {
        assert!(listing.contains(announced), "{announced}");
    }
}
