//! Which protected regions each block runs inside.

use std::collections::{BTreeMap, BTreeSet};

use crate::decompile::graph::cfg::{Block, Cfg};
use crate::decompile::ir::{Stmt, Terminator};

/// One level of protection around a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// Inside the region whose exceptions go to this `catch` handler.
    Catch(u32),
    /// Inside the region whose every exit runs the finalizer at this address.
    Finally(u32),
    /// Inside that finalizer itself. Nothing is protected by it any more.
    Finalizer(u32),
}

/// For every reachable block, the frames it is inside, outermost first.
pub struct Tries {
    stacks: BTreeMap<u32, Vec<Frame>>,
    /// Blocks jumped to from inside a region that was never left.
    pub unclosed: BTreeSet<u32>,
}

impl Tries {
    /// Returns `None` when regions do not nest: a region left that was never entered,
    /// or a handler shared by two regions.
    pub fn of(cfg: &Cfg) -> Option<Self> {
        let mut stacks: BTreeMap<u32, Vec<Frame>> = BTreeMap::new();
        let mut unclosed = BTreeSet::new();
        let mut pending = vec![(cfg.entry, Vec::new())];

        while let Some((address, stack)) = pending.pop() {
            let block = cfg.blocks.get(&address)?;
            let mut stack = entered(block, stack)?;

            // A block reached both inside and outside a region is outside it: the jump from inside
            // left the region without saying so, which the block's shorter stack records.
            if let Some(known) = stacks.get(&address) {
                let shared = shared_prefix(known, &stack);
                if shared < known.len() || shared < stack.len() {
                    unclosed.insert(address);
                }
                if shared == known.len() {
                    continue;
                }
                stack.truncate(shared);
            }

            pending.extend(successors(&block.terminator, &stack)?);
            stacks.insert(address, stack);
        }

        has_distinct_handlers(cfg).then_some(Self { stacks, unclosed })
    }

    /// The frames the block is inside, outermost first. Empty for an unreachable block.
    pub fn stack(&self, block: u32) -> &[Frame] {
        self.stacks.get(&block).map_or(&[], Vec::as_slice)
    }

    /// Where control can go when the block is abandoned: the nearest `catch` handler for an
    /// exception, and every enclosing finalizer, which a `return` runs as well.
    pub fn abandoned_to(&self, block: u32) -> BTreeSet<u32> {
        let stack = self.stack(block);
        let nearest = stack.iter().rev().find_map(|frame| match frame {
            Frame::Catch(handler) | Frame::Finally(handler) => Some(*handler),
            Frame::Finalizer(_) => None,
        });
        let finalizers = stack.iter().filter_map(|frame| match frame {
            Frame::Finally(finalizer) => Some(*finalizer),
            _ => None,
        });

        nearest.into_iter().chain(finalizers).collect()
    }

    pub fn is_reachable(&self, block: u32) -> bool {
        self.stacks.contains_key(&block)
    }

    pub fn any_catch(&self) -> bool {
        self.stacks
            .values()
            .flatten()
            .any(|frame| matches!(frame, Frame::Catch(_)))
    }
}

/// The stack a block runs under, given the stack it is reached with.
/// A finalizer begins by leaving its region; from there on it is its own level.
fn entered(block: &Block, mut stack: Vec<Frame>) -> Option<Vec<Frame>> {
    if block.statements.first() == Some(&Stmt::LeaveTry) {
        match stack.pop()? {
            Frame::Finally(finalizer) => stack.push(Frame::Finalizer(finalizer)),
            Frame::Catch(_) => {}
            Frame::Finalizer(_) => return None,
        }
    }
    Some(stack)
}

fn shared_prefix(known: &[Frame], new: &[Frame]) -> usize {
    known
        .iter()
        .zip(new)
        .take_while(|(known, new)| known == new)
        .count()
}

/// Each successor of a block with the frames it is entered under.
fn successors(terminator: &Terminator, stack: &[Frame]) -> Option<Vec<(u32, Vec<Frame>)>> {
    let mut stack = stack.to_vec();
    match terminator {
        Terminator::Try {
            handler,
            finally: true,
            ..
        } => stack.push(Frame::Finally(*handler)),
        Terminator::Try { handler, .. } => stack.push(Frame::Catch(*handler)),
        Terminator::EndFinally { .. } => {
            let Some(Frame::Finalizer(_)) = stack.pop() else {
                return None;
            };
        }
        _ => {}
    }

    let successors = terminator
        .successors()
        .into_iter()
        .map(|successor| (successor, stack.clone()));
    Some(successors.collect())
}

fn has_distinct_handlers(cfg: &Cfg) -> bool {
    let mut seen = BTreeSet::new();
    cfg.blocks.values().all(|block| match block.terminator {
        Terminator::Try { handler, .. } => seen.insert(handler),
        _ => true,
    })
}
