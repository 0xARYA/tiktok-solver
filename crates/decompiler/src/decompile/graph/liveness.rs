use std::collections::{BTreeMap, BTreeSet};

use crate::decompile::graph::cfg::{Block, Cfg};
use crate::decompile::graph::tries::Tries;

/// Registers that may still be read, per block.
#[derive(Default)]
pub struct Liveness {
    /// Live when the block is entered.
    pub before: BTreeMap<u32, BTreeSet<u32>>,
    /// Live when the block ends, or when it is abandoned for its exception handler.
    pub after: BTreeMap<u32, BTreeSet<u32>>,
}

pub fn liveness(cfg: &Cfg, tries: &Tries) -> Liveness {
    let mut live = Liveness::default();

    let mut changed = true;
    while changed {
        changed = false;
        for (address, block) in cfg.blocks.iter().rev() {
            let after: BTreeSet<u32> = cfg
                .successors(*address, tries)
                .iter()
                .filter_map(|successor| live.before.get(successor))
                .flatten()
                .copied()
                .collect();
            let before = live_before(block, after.clone());

            changed |= live.before.get(address) != Some(&before);
            live.before.insert(*address, before);
            live.after.insert(*address, after);
        }
    }
    live
}

/// The registers live on entry to a block, given those live when it ends.
fn live_before(block: &Block, mut live: BTreeSet<u32>) -> BTreeSet<u32> {
    live.extend(block.terminator.used());
    for statement in block.statements.iter().rev() {
        if let Some(defined) = statement.defined() {
            live.remove(&defined);
        }
        live.extend(statement.used());
    }
    live
}
