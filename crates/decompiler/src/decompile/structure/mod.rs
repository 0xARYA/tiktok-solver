//! Rebuilds loops, conditionals and `try` blocks from a control-flow graph.
//!
//! This follows Ramsey's "Beyond Relooper": walk the dominator tree, wrap each loop header in a
//! loop, and put a labeled block in front of each node that several paths merge into, so that
//! reaching it is a `break` out of that block. A protected region is rebuilt on its own, the same
//! way, and stands in the enclosing graph as one node whose exits are `break`s out of the `try`.

mod builder;
mod node;
mod shape;

use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::decompile::graph::cfg::Cfg;
use crate::decompile::graph::tries::{Frame, Tries};
use crate::decompile::ir::Terminator;

use builder::Builder;
use shape::Shape;

pub use node::Node;

pub struct Structured {
    pub nodes: Vec<Node>,
    /// Addresses of `finally` regions inside a `try`. When such a region's body throws, the
    /// dispatcher ends the function with an internal value; the rebuilt code rethrows instead.
    pub finally_inside_try: Vec<u32>,
}

/// The function body as structured code, or `None` when its control flow is irreducible.
pub fn structure(cfg: &Cfg, tries: &Tries) -> Option<Structured> {
    let graph = Graph {
        cfg,
        tries,
        finally_inside_try: RefCell::new(Vec::new()),
    };
    let nodes = graph.region(&[], cfg.entry, &|_| None)?;

    Some(Structured {
        nodes,
        finally_inside_try: graph.finally_inside_try.into_inner(),
    })
}

/// The code for going from a region to a block outside it, or `None` when none can be written.
type Leave<'a> = &'a dyn Fn(u32) -> Option<Vec<Node>>;

struct Graph<'a> {
    cfg: &'a Cfg,
    tries: &'a Tries,
    finally_inside_try: RefCell<Vec<u32>>,
}

impl Graph<'_> {
    /// Rebuilds the blocks that run inside exactly the regions in `stack`, starting at `entry`.
    fn region(&self, stack: &[Frame], entry: u32, leave: Leave) -> Option<Vec<Node>> {
        let blocks = self.cfg.blocks.keys().copied();
        let members: BTreeSet<u32> = blocks
            .filter(|block| self.tries.is_reachable(*block) && self.tries.stack(*block) == stack)
            .collect();
        let successors = |block: u32| -> Vec<u32> {
            let mut successors = self.successors(block);
            successors.retain(|successor| members.contains(successor));
            successors
        };
        let mut shape = Shape::of(entry, &successors)?;

        // Code inside a `try` can only reach what follows by `break`, so those blocks need labels.
        for block in &members {
            if let Terminator::Try { .. } = self.cfg.blocks[block].terminator {
                shape.merges.extend(successors(*block));
            }
        }

        let builder = Builder {
            graph: self,
            shape: &shape,
            members: &members,
            leave,
        };
        builder.tree(entry)
    }

    /// Where control can go after a block. For a block that opens a region, that is wherever the
    /// region (and its finalizer) is left for, and the `catch` handler when it has one.
    fn successors(&self, block: u32) -> Vec<u32> {
        let terminator = &self.cfg.blocks[&block].terminator;
        let Terminator::Try {
            handler, finally, ..
        } = *terminator
        else {
            return terminator.successors();
        };

        let levels = if finally {
            vec![
                self.inside(block, Frame::Finally(handler)),
                self.inside(block, Frame::Finalizer(handler)),
            ]
        } else {
            vec![self.inside(block, Frame::Catch(handler))]
        };
        let is_inside = |other: u32| {
            let stack = self.tries.stack(other);
            levels.iter().any(|level| stack.starts_with(level))
        };

        let mut exits = BTreeSet::new();
        for (address, member) in &self.cfg.blocks {
            if is_inside(*address) {
                exits.extend(member.terminator.successors());
            }
        }
        exits.retain(|exit| !is_inside(*exit));
        if !finally {
            exits.insert(handler);
        }
        exits.into_iter().collect()
    }

    /// The frames of code one level inside `block`, under `frame`.
    fn inside(&self, block: u32, frame: Frame) -> Vec<Frame> {
        let mut stack = self.tries.stack(block).to_vec();
        stack.push(frame);
        stack
    }
}
