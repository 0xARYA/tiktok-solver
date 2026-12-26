//! Jumps that go where control was going anyway.

use crate::decompile::structure::Node;

/// Removes `break` and `continue` in tail position that only restate where control goes next.
/// `breaks` are labels of blocks ending right here; `continues` are loops whose body ends right here.
pub(super) fn drop_redundant_jumps(nodes: &mut Vec<Node>, breaks: &[&str], continues: &[&str]) {
    if let Some((last, before)) = nodes.split_last_mut() {
        for node in before {
            drop_inside(node, &[], &[]);
        }
        drop_inside(last, breaks, continues);
    }

    let is_redundant = match nodes.last() {
        Some(Node::Break(label)) => breaks.contains(&label.as_str()),
        Some(Node::Continue(label)) => continues.contains(&label.as_str()),
        _ => false,
    };
    if is_redundant {
        nodes.pop();
    }
}

fn drop_inside(node: &mut Node, breaks: &[&str], continues: &[&str]) {
    match node {
        Node::If {
            then: first,
            otherwise: second,
            ..
        }
        | Node::Try {
            body: first,
            handler: second,
        } => {
            drop_redundant_jumps(first, breaks, continues);
            drop_redundant_jumps(second, breaks, continues);
        }

        Node::Block { label, body } => {
            let mut ending_here = breaks.to_vec();
            ending_here.push(label);
            drop_redundant_jumps(body, &ending_here, continues);
        }

        // Leaving a finalizer by a jump discards whatever was leaving the region, so only the body may.
        Node::Finally { body, finalizer } => {
            drop_redundant_jumps(body, breaks, continues);
            drop_redundant_jumps(finalizer, &[], &[]);
        }

        // The end of a loop body goes back to the top, not to whatever follows the loop.
        Node::Loop { label, body } | Node::While { label, body, .. } => {
            drop_redundant_jumps(body, &[], &[label.as_str()]);
        }

        _ => {}
    }
}
