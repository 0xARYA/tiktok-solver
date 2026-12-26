//! Makes rebuilt control flow read like written code: drops jumps that go where control
//! was going anyway, removes labels nothing uses, and turns guarded loops into `while` and `for`.

mod conditions;
mod handlers;
mod jumps;
mod labels;
mod loops;
mod single_reads;

use crate::decompile::fold::absorb_addition;
use crate::decompile::ir::Expr;
use crate::decompile::structure::Node;

use conditions::{conditional, short_circuits};
use handlers::handlers_into_catch;
use jumps::drop_redundant_jumps;
use labels::{block, drop_redundant_labels, inline_continuation};
use loops::{counting_loops, guarded_loop};
use single_reads::inline_single_reads;

pub use handlers::caught_stays_in_handlers;
pub use labels::uses_label;

pub fn tidy(mut nodes: Vec<Node>) -> Vec<Node> {
    loop {
        let before = nodes.clone();
        nodes = inline_single_reads(rewrite_bottom_up(nodes));
        drop_redundant_jumps(&mut nodes, &[], &[]);

        if nodes == before {
            break;
        }
    }

    nodes = counting_loops(nodes);
    drop_redundant_labels(&mut nodes, None);
    nodes
}

fn rewrite_bottom_up(nodes: Vec<Node>) -> Vec<Node> {
    let mut output = Vec::with_capacity(nodes.len());
    for node in inline_continuation(nodes) {
        match node.map_bodies(rewrite_bottom_up) {
            Node::If {
                condition,
                then,
                otherwise,
            } => output.extend(conditional(condition, then, otherwise)),
            Node::Block { label, body } => output.extend(block(label, body)),
            Node::Loop { label, body } => output.extend(guarded_loop(label, body)),
            node => output.push(node),
        }
    }

    merge_literals(short_circuits(handlers_into_catch(output)))
}

/// A literal and the statements adding to it can end up next to each other only once the
/// conditions between them have become expressions; they are merged here as folding does.
fn merge_literals(nodes: Vec<Node>) -> Vec<Node> {
    let mut output: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        if let Some(Node::Statement(literal)) = output.last_mut()
            && let Node::Statement(next) = &node
            && absorb_addition(literal, next)
        {
            continue;
        }
        output.push(node);
    }
    output
}

/// Whether control never runs off the end of these nodes.
fn leaves(nodes: &[Node]) -> bool {
    matches!(
        nodes.last(),
        Some(Node::Break(_) | Node::Continue(_) | Node::Return(_) | Node::Throw(_))
    )
}

fn reads(expression: &Expr, register: u32) -> bool {
    let mut registers = Vec::new();
    expression.registers(&mut registers);
    registers.contains(&register)
}

/// A condition true exactly when `condition` is false.
fn negate(condition: Expr) -> Expr {
    match condition {
        Expr::Unary("!", inner) => *inner,
        condition => Expr::Unary("!", Box::new(condition)),
    }
}

#[cfg(test)]
mod tests {
    use super::tidy;
    use crate::decompile::ir::{Expr, Stmt};
    use crate::decompile::structure::Node;

    fn statement(register: u32) -> Node {
        Node::Statement(Stmt::Assign {
            register,
            value: Expr::Literal("0".into()),
        })
    }

    #[test]
    fn code_after_a_block_left_once_moves_to_where_it_is_left() {
        let leave = Node::If {
            condition: Expr::Register(7),
            then: vec![statement(8), Node::Break("to_a".into())],
            otherwise: vec![],
        };
        let block = Node::Block {
            label: "to_a".into(),
            body: vec![leave, Node::Return(Expr::Register(1))],
        };
        let nodes = vec![block, statement(9), Node::Return(Expr::Register(2))];

        let moved = Node::If {
            condition: Expr::Register(7),
            then: vec![statement(8), statement(9), Node::Return(Expr::Register(2))],
            otherwise: vec![],
        };
        assert_eq!(tidy(nodes), [moved, Node::Return(Expr::Register(1))]);
    }

    #[test]
    fn a_block_left_from_the_end_of_an_if_becomes_if_else() {
        let skip = Node::If {
            condition: Expr::Register(7),
            then: vec![statement(8), Node::Break("to_a".into())],
            otherwise: vec![],
        };
        let block = Node::Block {
            label: "to_a".into(),
            body: vec![skip, statement(9)],
        };

        let branch = Node::If {
            condition: Expr::Register(7),
            then: vec![statement(8)],
            otherwise: vec![statement(9)],
        };
        assert_eq!(tidy(vec![block, statement(10)]), [branch, statement(10)]);
    }

    #[test]
    fn a_loop_guarded_at_the_top_becomes_a_while() {
        let exit = Node::If {
            condition: Expr::Register(7),
            then: vec![statement(8), Node::Continue("loop_a".into())],
            otherwise: vec![Node::Break("to_b".into())],
        };
        let block = Node::Block {
            label: "to_b".into(),
            body: vec![Node::Loop {
                label: "loop_a".into(),
                body: vec![exit],
            }],
        };

        let looping = Node::While {
            label: "loop_a".into(),
            condition: Expr::Register(7),
            body: vec![statement(8)],
        };
        assert_eq!(tidy(vec![block, statement(9)]), [looping, statement(9)]);
    }
}
