//! `catch` clauses: where the handler's code sits, and how it gets the caught value.

use crate::decompile::ir::Expr;
use crate::decompile::structure::Node;

use super::leaves;

/// Whether every read of the caught value is in the handler of the `catch` that caught it,
/// before any other `catch` can run. Then the `catch` parameter itself can carry the value.
pub fn caught_stays_in_handlers(nodes: &[Node]) -> bool {
    reads_only_own(nodes, &mut false)
}

/// A `try` whose body never runs off its end is followed only by its handler's code,
/// so that code belongs in the `catch` clause.
pub(super) fn handlers_into_catch(mut nodes: Vec<Node>) -> Vec<Node> {
    let is_try_that_leaves = |node: &Node| matches!(node, Node::Try { body, .. } if leaves(body));
    let Some(index) = nodes.iter().position(is_try_that_leaves) else {
        return nodes;
    };

    let rest = nodes.split_off(index + 1);
    if let Some(Node::Try { handler, .. }) = nodes.last_mut() {
        handler.extend(rest);
    }
    nodes
}

/// Walks in the order the code runs. `is_own` says whether the caught value is, at this point,
/// the one the enclosing handler caught.
fn reads_only_own(nodes: &[Node], is_own: &mut bool) -> bool {
    nodes.iter().all(|node| {
        if !*is_own && node.expressions().into_iter().any(reads_caught) {
            return false;
        }

        match node {
            Node::Try { body, handler } => {
                let only_own = reads_only_own(body, is_own) && reads_only_own(handler, &mut true);
                *is_own = false;
                only_own
            }

            Node::While { body, .. } | Node::Loop { body, .. } | Node::For { body, .. } => {
                // An earlier turn of the loop may have caught something else.
                *is_own &= !contains_try(body);
                reads_only_own(body, is_own)
            }

            node => node
                .bodies()
                .into_iter()
                .all(|body| reads_only_own(body, is_own)),
        }
    })
}

fn reads_caught(expression: &Expr) -> bool {
    *expression == Expr::Caught || expression.children().into_iter().any(reads_caught)
}

fn contains_try(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| {
        matches!(node, Node::Try { .. }) || node.bodies().into_iter().any(|body| contains_try(body))
    })
}
