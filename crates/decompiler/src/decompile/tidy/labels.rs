//! Labeled blocks: the ones nothing needs, and the ones an `if`/`else` says better.

use crate::decompile::structure::Node;

use super::leaves;

pub fn uses_label(nodes: &[Node], label: &str) -> bool {
    label_uses(nodes, label) > 0
}

/// When a block is left by exactly one `break`, the code after the block can sit where that
/// `break` is, and the block is not needed:
/// `L: { A; if (c) { B; break L; } C; return; } D; return;` is `A; if (c) { B; D; return; } C; return;`.
pub(super) fn inline_continuation(mut nodes: Vec<Node>) -> Vec<Node> {
    let is_left_once = |index: &usize| match &nodes[*index] {
        Node::Block { label, body } => {
            leaves(body) && leaves(&nodes[index + 1..]) && label_uses(body, label) == 1
        }
        _ => false,
    };
    let Some(index) = (0..nodes.len()).find(is_left_once) else {
        return nodes;
    };

    let continuation = nodes.split_off(index + 1);
    if let Some(Node::Block { label, body }) = nodes.last_mut()
        && replace_break(body, label, &continuation)
    {
        let body = std::mem::take(body);
        nodes.pop();
        nodes.extend(body);
    } else {
        nodes.extend(continuation);
    }
    nodes
}

/// A block whose label nothing breaks to is just its body. A guard that leaves the block makes
/// the rest of it an `else`: `L: { A; if (c) { B; break L; } C; }` is
/// `L: { A; if (c) { B; } else { C; } }`, and a label nothing names any more is dropped.
/// A run of such guards becomes an `if` / `else if` chain.
pub(super) fn block(label: String, body: Vec<Node>) -> Vec<Node> {
    let body = guards_into_else(body, &label);

    if uses_label(&body, &label) {
        vec![Node::Block { label, body }]
    } else {
        body
    }
}

/// Drops the label from a `break`/`continue` that names the loop it already sits in, since a
/// plain `break`/`continue` leaves or repeats that same loop. The loop then keeps its label only
/// where an outer jump still names it. Blocks are stepped over: a jump is unlabeled only against
/// the nearest loop around it.
pub(super) fn drop_redundant_labels(nodes: &mut [Node], nearest_loop: Option<&str>) {
    for node in nodes {
        match node {
            Node::Break(label) | Node::Continue(label) if nearest_loop == Some(label) => {
                label.clear();
            }
            Node::Loop { label, body }
            | Node::While { label, body, .. }
            | Node::For { label, body, .. } => drop_redundant_labels(body, Some(label)),
            node => {
                for body in node.bodies_mut() {
                    drop_redundant_labels(body, nearest_loop);
                }
            }
        }
    }
}

/// How many `break`s and `continue`s name the label.
fn label_uses(nodes: &[Node], label: &str) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            Node::Break(target) | Node::Continue(target) => usize::from(target == label),
            node => node
                .bodies()
                .into_iter()
                .map(|body| label_uses(body, label))
                .sum(),
        })
        .sum()
}

/// Replaces `break label` by `continuation`, unless the `break` sits in a loop or a `try` body,
/// where the moved code would repeat or become protected. Returns whether it was replaced.
fn replace_break(nodes: &mut Vec<Node>, label: &str, continuation: &[Node]) -> bool {
    if ends_in_break(nodes, label) {
        nodes.pop();
        nodes.extend_from_slice(continuation);
        return true;
    }

    nodes.iter_mut().any(|node| match node {
        Node::If {
            then, otherwise, ..
        } => {
            replace_break(then, label, continuation)
                || replace_break(otherwise, label, continuation)
        }
        Node::Block { body, .. } => replace_break(body, label, continuation),
        Node::Try { handler, .. } => replace_break(handler, label, continuation),
        _ => false,
    })
}

/// Rewrites the guards of statements that end where the block does. What follows a guard
/// becomes its `else`, and the arms of a final `if` end there too, so their guards follow.
fn guards_into_else(mut nodes: Vec<Node>, label: &str) -> Vec<Node> {
    let is_guard = |node: &Node| match node {
        Node::If {
            then, otherwise, ..
        } => otherwise.is_empty() && ends_in_break(then, label),
        _ => false,
    };

    if let Some(index) = nodes.iter().position(is_guard) {
        let rest = nodes.split_off(index + 1);
        if let Some(Node::If {
            then, otherwise, ..
        }) = nodes.last_mut()
        {
            then.pop();
            *otherwise = rest;
        }
    }

    if let Some(Node::If {
        then, otherwise, ..
    }) = nodes.last_mut()
    {
        *then = guards_into_else(std::mem::take(then), label);
        *otherwise = guards_into_else(std::mem::take(otherwise), label);
    }
    nodes
}

fn ends_in_break(nodes: &[Node], label: &str) -> bool {
    matches!(nodes.last(), Some(Node::Break(target)) if target == label)
}

#[cfg(test)]
mod tests {
    use super::drop_redundant_labels;
    use crate::decompile::structure::Node;

    #[test]
    fn a_jump_loses_its_label_only_in_the_loop_it_names() {
        let looping = |label: &str, body| Node::Loop {
            label: label.into(),
            body,
        };
        let mut nodes = [looping(
            "loop_a",
            vec![
                looping("loop_b", vec![Node::Continue("loop_a".into())]),
                Node::Break("loop_a".into()),
            ],
        )];
        drop_redundant_labels(&mut nodes, None);

        let expected = [looping(
            "loop_a",
            vec![
                looping("loop_b", vec![Node::Continue("loop_a".into())]),
                Node::Break(String::new()),
            ],
        )];
        assert_eq!(nodes, expected);
    }
}
