//! The dominator tree of a region, and what it says about loops and merge points.

use std::collections::{BTreeMap, BTreeSet};

type Successors<'a> = &'a dyn Fn(u32) -> Vec<u32>;

/// What the dominator tree says about each block.
pub struct Shape {
    /// Position in reverse postorder; smaller comes first.
    pub order: BTreeMap<u32, usize>,
    /// Blocks each block immediately dominates.
    pub dominated: BTreeMap<u32, Vec<u32>>,
    /// Blocks entered from more than one earlier block.
    pub merges: BTreeSet<u32>,
    /// Blocks some later block jumps back to.
    pub loop_headers: BTreeSet<u32>,
}

impl Shape {
    /// Returns `None` for an irreducible graph: a jump into a loop that bypasses its header.
    pub fn of(entry: u32, successors: Successors) -> Option<Self> {
        let reverse_postorder = reverse_postorder(entry, successors);
        let order: BTreeMap<u32, usize> = reverse_postorder.iter().copied().zip(0..).collect();
        let predecessors = predecessors(&reverse_postorder, successors);
        let dominators = immediate_dominators(&reverse_postorder, &order, &predecessors);

        let mut merges = BTreeSet::new();
        let mut loop_headers = BTreeSet::new();
        for (block, sources) in &predecessors {
            let (backward, forward): (Vec<u32>, Vec<u32>) = sources
                .iter()
                .partition(|source| order[*source] >= order[block]);

            let bypasses_header = |source: &u32| !dominates(&dominators, *block, *source);
            if backward.iter().any(bypasses_header) {
                return None;
            }
            if !backward.is_empty() {
                loop_headers.insert(*block);
            }
            if forward.len() > 1 {
                merges.insert(*block);
            }
        }

        let mut dominated: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (block, dominator) in &dominators {
            if block != dominator {
                dominated.entry(*dominator).or_default().push(*block);
            }
        }

        Some(Self {
            order,
            dominated,
            merges,
            loop_headers,
        })
    }
}

fn reverse_postorder(entry: u32, successors: Successors) -> Vec<u32> {
    fn visit(
        block: u32,
        successors: Successors,
        seen: &mut BTreeSet<u32>,
        postorder: &mut Vec<u32>,
    ) {
        if !seen.insert(block) {
            return;
        }
        for successor in successors(block) {
            visit(successor, successors, seen, postorder);
        }
        postorder.push(block);
    }

    let mut postorder = Vec::new();
    visit(entry, successors, &mut BTreeSet::new(), &mut postorder);
    postorder.reverse();
    postorder
}

fn predecessors(blocks: &[u32], successors: Successors) -> BTreeMap<u32, Vec<u32>> {
    let mut predecessors: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for block in blocks {
        for successor in successors(*block) {
            predecessors.entry(successor).or_default().push(*block);
        }
    }
    predecessors
}

/// Cooper, Harvey and Kennedy's iterative algorithm. The entry maps to itself.
fn immediate_dominators(
    reverse_postorder: &[u32],
    order: &BTreeMap<u32, usize>,
    predecessors: &BTreeMap<u32, Vec<u32>>,
) -> BTreeMap<u32, u32> {
    let entry = reverse_postorder[0];
    let mut dominators = BTreeMap::from([(entry, entry)]);

    let intersect = |dominators: &BTreeMap<u32, u32>, mut left: u32, mut right: u32| {
        while left != right {
            while order[&left] > order[&right] {
                left = dominators[&left];
            }
            while order[&right] > order[&left] {
                right = dominators[&right];
            }
        }
        left
    };

    let mut changed = true;
    while changed {
        changed = false;
        for block in &reverse_postorder[1..] {
            let dominator = predecessors[block]
                .iter()
                .copied()
                .filter(|source| dominators.contains_key(source))
                .reduce(|left, right| intersect(&dominators, left, right))
                .expect("reverse postorder puts a predecessor before each block");
            changed |= dominators.insert(*block, dominator) != Some(dominator);
        }
    }
    dominators
}

fn dominates(dominators: &BTreeMap<u32, u32>, dominator: u32, mut block: u32) -> bool {
    while block != dominator {
        let parent = dominators[&block];
        if parent == block {
            return false;
        }
        block = parent;
    }
    true
}
