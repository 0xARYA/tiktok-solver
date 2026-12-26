//! Writes a region's blocks as nested code, following its dominator tree.

use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::shape::Shape;
use super::{Graph, Leave, Node};
use crate::decompile::graph::tries::Frame;
use crate::decompile::ir::{Stmt, Terminator};

/// Every function here gives `None` when the code cannot be written.
pub struct Builder<'a> {
    pub graph: &'a Graph<'a>,
    pub shape: &'a Shape,
    /// The blocks being rebuilt at this level.
    pub members: &'a BTreeSet<u32>,
    pub leave: Leave<'a>,
}

impl Builder<'_> {
    /// The block and everything it dominates.
    pub fn tree(&self, block: u32) -> Option<Vec<Node>> {
        let dominated = self.shape.dominated.get(&block).into_iter().flatten();
        let mut merges: Vec<u32> = dominated
            .copied()
            .filter(|child| self.shape.merges.contains(child))
            .collect();
        merges.sort_by_key(|merge| Reverse(self.shape.order[merge]));

        let body = self.within(block, &merges)?;
        if !self.shape.loop_headers.contains(&block) {
            return Some(body);
        }
        let label = loop_label(block);
        Some(vec![Node::Loop { label, body }])
    }

    /// The block's own code, inside one labeled block per merge point it dominates.
    fn within(&self, block: u32, merges: &[u32]) -> Option<Vec<Node>> {
        let [merge, inner @ ..] = merges else {
            return self.code(block);
        };

        let before = Node::Block {
            label: block_label(*merge),
            body: self.within(block, inner)?,
        };
        let mut nodes = vec![before];
        nodes.extend(self.tree(*merge)?);
        Some(nodes)
    }

    fn code(&self, address: u32) -> Option<Vec<Node>> {
        let block = &self.graph.cfg.blocks[&address];
        let mut nodes: Vec<Node> = block
            .statements
            .iter()
            .filter(|statement| **statement != Stmt::LeaveTry)
            .cloned()
            .map(Node::Statement)
            .collect();

        match &block.terminator {
            Terminator::Jump(target) | Terminator::EndFinally { next: target } => {
                nodes.extend(self.branch(address, *target)?)
            }
            Terminator::Branch {
                condition,
                taken,
                otherwise,
            } => nodes.push(Node::If {
                condition: condition.clone(),
                then: self.branch(address, *taken)?,
                otherwise: self.branch(address, *otherwise)?,
            }),
            Terminator::Return(value) => nodes.push(Node::Return(value.clone())),
            Terminator::Throw(value) => nodes.push(Node::Throw(value.clone())),
            Terminator::Try {
                body,
                handler,
                finally: false,
            } => nodes.push(self.catch(address, *body, *handler)?),
            Terminator::Try {
                body,
                handler,
                finally: true,
            } => nodes.extend(self.finally(address, *body, *handler)?),
        }
        Some(nodes)
    }

    /// `try { body } catch { handler }`
    fn catch(&self, address: u32, body: u32, handler: u32) -> Option<Node> {
        let stack = self.graph.inside(address, Frame::Catch(handler));
        let leave = |target| self.jump(address, target);

        Some(Node::Try {
            body: self.graph.region(&stack, body, &leave)?,
            handler: self.jump(address, handler)?,
        })
    }

    /// `try { body } finally { finalizer }`, then on to wherever the finalizer continues.
    ///
    /// Reaching the finalizer from the body is falling out of the `try`; leaving the finalizer for the
    /// code after it is falling out of the `finally`. A `break` to an inner label says either.
    fn finally(&self, address: u32, body: u32, finalizer: u32) -> Option<Vec<Node>> {
        self.note_if_protected(address);

        let body_end = format!("end_try_{finalizer:06x}");
        let leave_body = |target: u32| {
            if target == finalizer {
                Some(vec![Node::Break(body_end.clone())])
            } else {
                self.jump(address, target)
            }
        };
        let stack = self.graph.inside(address, Frame::Finally(finalizer));
        let body = self.graph.region(&stack, body, &leave_body)?;

        let finalizer_end = format!("end_finally_{finalizer:06x}");
        let continuation = Cell::new(None);
        let leave_finalizer = |target: u32| {
            // There is one place after a `finally` statement, so only one block can follow it.
            let other = continuation.replace(Some(target));
            let is_only = other.is_none_or(|other| other == target);
            is_only.then(|| vec![Node::Break(finalizer_end.clone())])
        };
        let stack = self.graph.inside(address, Frame::Finalizer(finalizer));
        let finalizer = self.graph.region(&stack, finalizer, &leave_finalizer)?;

        let labeled = |label, body| vec![Node::Block { label, body }];
        let mut nodes = vec![Node::Finally {
            body: labeled(body_end.clone(), body),
            finalizer: labeled(finalizer_end.clone(), finalizer),
        }];
        if let Some(next) = continuation.get() {
            nodes.extend(self.jump(address, next)?);
        }
        Some(nodes)
    }

    /// Records a `finally` region that sits inside a `try`.
    fn note_if_protected(&self, address: u32) {
        let mut frames = self.graph.tries.stack(address).iter();
        if frames.any(|frame| !matches!(frame, Frame::Finalizer(_))) {
            self.graph.finally_inside_try.borrow_mut().push(address);
        }
    }

    /// Going from `source` to `target`: back to a loop, out to a merge point, or straight into the target.
    fn branch(&self, source: u32, target: u32) -> Option<Vec<Node>> {
        let is_plain_successor = self.members.contains(&target)
            && self.shape.order[&target] > self.shape.order[&source]
            && !self.shape.merges.contains(&target);
        if is_plain_successor {
            self.tree(target)
        } else {
            self.jump(source, target)
        }
    }

    /// Going to `target` by a jump statement alone.
    fn jump(&self, source: u32, target: u32) -> Option<Vec<Node>> {
        if !self.members.contains(&target) {
            return (self.leave)(target);
        }

        let is_backward = self.shape.order[&target] <= self.shape.order[&source];
        let jump = if is_backward {
            Node::Continue(loop_label(target))
        } else {
            Node::Break(block_label(target))
        };
        Some(vec![jump])
    }
}

fn loop_label(block: u32) -> String {
    format!("loop_{block:06x}")
}

fn block_label(block: u32) -> String {
    format!("to_{block:06x}")
}
