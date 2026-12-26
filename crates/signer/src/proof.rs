use sha2::{Digest, Sha256};

use crate::build::{ExtraScript, Operand, Operation, Step};
use crate::digest::hex;

/// Runs the extra script's `computeExProof`.
pub fn compute(steps: &[Step], seed: u32) -> u32 {
    let mut results: Vec<u32> = Vec::with_capacity(steps.len());

    for step in steps {
        let value = |operand| match operand {
            Operand::Seed => seed,
            Operand::Number(number) => number,
            Operand::Step(position) => results[position],
        };
        let (left, right) = (value(step.left), value(step.right));

        results.push(match step.operation {
            Operation::Xor => left ^ right,
            Operation::Or => left | right,
            Operation::Add => left.wrapping_add(right),
            Operation::Multiply => left.wrapping_mul(right),
            Operation::ShiftLeft => left.wrapping_shl(right),
            Operation::ShiftRight => left.wrapping_shr(right),
        });
    }

    results.last().copied().unwrap_or_default()
}

/// The main script's digest of the seed the extra script announces, or `0` without one.
pub fn seed_digest(extra: &ExtraScript) -> String {
    if extra.seed == 0 {
        return "0".into();
    }

    let digest = Sha256::new()
        .chain_update("wmsdk:ex_bundle_wire:v1|")
        .chain_update(extra.seed.to_be_bytes())
        .finalize();
    hex(&digest[..16])
}
