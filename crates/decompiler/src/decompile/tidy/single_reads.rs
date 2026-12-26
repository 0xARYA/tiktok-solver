//! Values the structured code keeps in a register for one read on the next line.
//!
//! Folding works on basic blocks, before conditions are combined. `r7 = a || b; return r7;`
//! only exists afterwards, and is `return a || b;` when nothing else ever reads `r7`.

use std::collections::{BTreeMap, BTreeSet};

use crate::decompile::fold::place_first;
use crate::decompile::ir::{Expr, Stmt};
use crate::decompile::structure::Node;

pub(super) fn inline_single_reads(nodes: Vec<Node>) -> Vec<Node> {
    let mut reads = BTreeMap::new();
    count_reads(&nodes, &mut reads);
    inline(nodes, &reads, &BTreeSet::new())
}

/// `caught` are the registers that are read after an exception in these nodes is caught.
fn inline(nodes: Vec<Node>, reads: &BTreeMap<u32, usize>, caught: &BTreeSet<u32>) -> Vec<Node> {
    let mut output: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let mut node = inline_in_bodies(node, reads, caught);

        if let Some(Node::Statement(Stmt::Assign { register, value })) = output.last() {
            let is_read_once = reads.get(register) == Some(&1);
            let is_step = !caught.contains(register) && is_next_step(&node, *register);
            if (is_read_once || is_step) && place_first(evaluated_once(&mut node), *register, value)
            {
                output.pop();
            }
        }
        output.push(node);
    }
    output
}

fn inline_in_bodies(mut node: Node, reads: &BTreeMap<u32, usize>, caught: &BTreeSet<u32>) -> Node {
    if let Node::Try {
        body: protected,
        handler: rest,
    }
    | Node::Finally {
        body: protected,
        finalizer: rest,
    } = &mut node
    {
        let caught_inside = &read_outside(protected, reads) | caught;
        *protected = inline(std::mem::take(protected), reads, &caught_inside);
        *rest = inline(std::mem::take(rest), reads, caught);
        return node;
    }

    node.map_bodies(|body| inline(body, reads, caught))
}

/// The registers something other than these nodes reads.
fn read_outside(nodes: &[Node], reads: &BTreeMap<u32, usize>) -> BTreeSet<u32> {
    let mut inside = BTreeMap::new();
    count_reads(nodes, &mut inside);

    reads
        .iter()
        .filter(|(register, all)| inside.get(register) != Some(all))
        .map(|(register, _)| *register)
        .collect()
}

/// `r = f(r)`, reading `r` once: the value before it has no other reader.
fn is_next_step(node: &Node, register: u32) -> bool {
    let Node::Statement(Stmt::Assign {
        register: assigned,
        value,
    }) = node
    else {
        return false;
    };

    let mut read = Vec::new();
    value.registers(&mut read);
    *assigned == register && read.iter().filter(|read| **read == register).count() == 1
}

/// The expressions a node evaluates exactly once, before anything nested in it runs.
fn evaluated_once(node: &mut Node) -> Vec<&mut Expr> {
    match node {
        Node::Statement(statement) => statement.expressions_mut(),
        Node::If { condition, .. } => vec![condition],
        Node::Return(value) | Node::Throw(value) => vec![value],
        _ => Vec::new(),
    }
}

fn count_reads(nodes: &[Node], reads: &mut BTreeMap<u32, usize>) {
    for node in nodes {
        let mut registers = Vec::new();
        for expression in node.expressions() {
            expression.registers(&mut registers);
        }
        for register in registers {
            *reads.entry(register).or_default() += 1;
        }

        for body in node.bodies() {
            count_reads(body, reads);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::inline_single_reads;
    use crate::decompile::ir::{Expr, Stmt};
    use crate::decompile::structure::Node;

    /// `r7 = g; r7 = r7.a;`
    fn steps() -> Vec<Node> {
        let assign = |value| Node::Statement(Stmt::Assign { register: 7, value });
        let key = Expr::Literal("\"a\"".into());
        let second = Expr::Member(Box::new(Expr::Register(7)), Box::new(key));
        vec![assign(Expr::Opaque("g".into())), assign(second)]
    }

    #[test]
    fn steps_of_one_register_become_one() {
        assert_eq!(inline_single_reads(steps()).len(), 1);
    }

    /// If `r7.a` throws, the handler sees `g`.
    #[test]
    fn steps_a_handler_can_see_between_stay_apart() {
        let guarded = Node::Try {
            body: steps(),
            handler: vec![Node::Return(Expr::Register(7))],
        };
        assert_eq!(inline_single_reads(vec![guarded.clone()]), [guarded]);
    }

    /// `r7 = r8; return r7++;`
    #[test]
    fn a_register_that_is_updated_keeps_its_own_value() {
        let copy = Node::Statement(Stmt::Assign {
            register: 7,
            value: Expr::Register(8),
        });
        let update = Expr::PostUpdate("++", Box::new(Expr::Register(7)));
        let nodes = vec![copy, Node::Return(update)];
        assert_eq!(inline_single_reads(nodes.clone()), nodes);
    }
}
