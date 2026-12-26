//! Endless loops that are really `while` loops, and `while` loops that count.

use crate::decompile::ir::{Expr, Stmt};
use crate::decompile::structure::Node;

use super::labels::uses_label;
use super::{leaves, negate, reads};

/// A loop that tests once at its top is a `while`:
/// `for (;;) { if (c) <leave>; body }` is `while (!c) { body }` followed by the leaving code, and
/// `for (;;) { if (c) { body; continue; } <leave> }` is `while (c) { body }` followed by the leaving code.
pub(super) fn guarded_loop(label: String, mut body: Vec<Node>) -> Vec<Node> {
    let [
        Node::If {
            condition,
            then,
            otherwise,
        },
        rest @ ..,
    ] = body.as_mut_slice()
    else {
        return vec![Node::Loop { label, body }];
    };

    let leaves_first = otherwise.is_empty() && leaves(then) && !uses_label(then, &label);
    let repeats_first = otherwise.is_empty()
        && matches!(then.last(), Some(Node::Continue(target)) if *target == label)
        && leaves(rest)
        && !uses_label(rest, &label);
    if !leaves_first && !repeats_first {
        return vec![Node::Loop { label, body }];
    }

    let condition = condition.clone();
    let mut then = std::mem::take(then);
    body.remove(0);

    let (condition, repeated, leaving) = if leaves_first {
        (negate(condition), body, then)
    } else {
        then.pop();
        (condition, then, body)
    };

    let mut nodes = vec![Node::While {
        label,
        condition,
        body: repeated,
    }];
    nodes.extend(leaving);
    nodes
}

pub(super) fn counting_loops(nodes: Vec<Node>) -> Vec<Node> {
    let mut output: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let node = node.map_bodies(counting_loops);
        if let Some(counting) = output.last().and_then(|init| counting_loop(init, &node)) {
            output.pop();
            output.push(counting);
        } else {
            output.push(node);
        }
    }
    output
}

/// `r = init; while (test) { ...; r++; }` is `for (r = init; test; r++) { ... }` when the test
/// reads `r`. A `continue` would skip the update in the `while` and run it in the `for`, so a
/// loop that has one stays as it is.
fn counting_loop(init: &Node, looping: &Node) -> Option<Node> {
    let Node::Statement(init @ Stmt::Assign { register, .. }) = init else {
        return None;
    };
    let Node::While {
        label,
        condition,
        body,
    } = looping
    else {
        return None;
    };
    let Some((Node::Statement(update), body)) = body.split_last() else {
        return None;
    };

    let steps = match update {
        Stmt::Assign {
            register: stepped,
            value,
        } => stepped == register && reads(value, *register),
        Stmt::Evaluate(Expr::PostUpdate(_, place)) => **place == Expr::Register(*register),
        _ => false,
    };
    let is_counting = steps && reads(condition, *register) && !uses_label(body, label);

    is_counting.then(|| Node::For {
        label: label.clone(),
        init: init.clone(),
        condition: condition.clone(),
        update: update.clone(),
        body: body.to_vec(),
    })
}
