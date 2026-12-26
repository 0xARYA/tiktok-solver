//! Conditionals: branch order, `?:`, and `&&` / `||`.

use crate::decompile::ir::{Expr, Stmt};
use crate::decompile::structure::Node;

use super::{leaves, negate, reads};

/// Puts the branch that leaves first, so the other needs no `else`.
pub(super) fn conditional(condition: Expr, then: Vec<Node>, otherwise: Vec<Node>) -> Vec<Node> {
    if then.is_empty() && otherwise.is_empty() {
        return vec![Node::Statement(Stmt::Evaluate(condition))];
    }
    if let Some(assignment) = ternary(&condition, &then, &otherwise) {
        return vec![Node::Statement(assignment)];
    }
    if then.is_empty() || (leaves(&otherwise) && !leaves(&then)) {
        return conditional(negate(condition), otherwise, then);
    }

    let (otherwise, after) = if leaves(&then) {
        (Vec::new(), otherwise)
    } else {
        (otherwise, Vec::new())
    };
    let mut nodes = vec![Node::If {
        condition,
        then,
        otherwise,
    }];
    nodes.extend(after);
    nodes
}

/// `r = a; if (!r) { r = b; }` is `r = a || b;`, and `r = a; if (r) { r = b; }` is `r = a && b;`.
/// The test may be on a copy: `r = s; if (!s) { r = b; }` is `r = s || b;`.
/// With nothing before it, `if (r) { r = b; }` is `r = r && b;`.
pub(super) fn short_circuits(nodes: Vec<Node>) -> Vec<Node> {
    let mut output: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let Some(guarded) = Guarded::of(&node) else {
            output.push(node);
            continue;
        };

        let left = if let Some(value) = guarded.value_before(output.last()) {
            output.pop();
            value
        } else if guarded.tested == guarded.target {
            Expr::Register(guarded.target)
        } else {
            output.push(node);
            continue;
        };
        output.push(guarded.after(left));
    }
    output
}

/// `if (c) { r = a; } else { r = b; }` is `r = c ? a : b;`.
fn ternary(condition: &Expr, then: &[Node], otherwise: &[Node]) -> Option<Stmt> {
    let (register, value) = sole_assignment(then)?;
    let (other_register, alternative) = sole_assignment(otherwise)?;

    (register == other_register).then(|| Stmt::Assign {
        register,
        value: Expr::Conditional(
            Box::new(condition.clone()),
            Box::new(value.clone()),
            Box::new(alternative.clone()),
        ),
    })
}

/// `if (tested) { target = value; }` or `if (!tested) { target = value; }`, with no `else`.
struct Guarded<'n> {
    tested: u32,
    /// `&&` when the value is computed for a truthy `tested`, `||` for a falsy one.
    operator: &'static str,
    target: u32,
    value: &'n Expr,
}

impl<'n> Guarded<'n> {
    fn of(node: &'n Node) -> Option<Self> {
        let Node::If {
            condition,
            then,
            otherwise,
        } = node
        else {
            return None;
        };
        if !otherwise.is_empty() {
            return None;
        }

        let (tested, operator) = match condition {
            Expr::Unary("!", tested) => (tested.as_ref(), "||"),
            tested => (tested, "&&"),
        };
        let Expr::Register(tested) = *tested else {
            return None;
        };
        let (target, value) = sole_assignment(then)?;

        Some(Self {
            tested,
            operator,
            target,
            value,
        })
    }

    /// What the node before assigns to the target, when that is also what the condition tests.
    fn value_before(&self, before: Option<&Node>) -> Option<Expr> {
        let Some(Node::Statement(Stmt::Assign { register, value })) = before else {
            return None;
        };
        let is_tested = self.tested == self.target || *value == Expr::Register(self.tested);
        // Put before the assignment, the guarded value would read what the register held earlier.
        let can_move = !reads(self.value, self.target);

        (*register == self.target && is_tested && can_move).then(|| value.clone())
    }

    fn after(&self, left: Expr) -> Node {
        Node::Statement(Stmt::Assign {
            register: self.target,
            value: Expr::Logical(self.operator, Box::new(left), Box::new(self.value.clone())),
        })
    }
}

/// The register and its value, when the nodes are exactly one assignment.
fn sole_assignment(nodes: &[Node]) -> Option<(u32, &Expr)> {
    match nodes {
        [Node::Statement(Stmt::Assign { register, value })] => Some((*register, value)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{conditional, short_circuits};
    use crate::decompile::ir::{Expr, Stmt};
    use crate::decompile::structure::Node;

    fn assign(register: u32, value: Expr) -> Node {
        Node::Statement(Stmt::Assign { register, value })
    }

    #[test]
    fn two_branches_assigning_one_register_are_a_conditional() {
        let nodes = conditional(
            Expr::Register(9),
            vec![assign(7, Expr::Register(1))],
            vec![assign(7, Expr::Register(2))],
        );

        let choice = Expr::Conditional(
            Box::new(Expr::Register(9)),
            Box::new(Expr::Register(1)),
            Box::new(Expr::Register(2)),
        );
        assert_eq!(nodes, [assign(7, choice)]);
    }

    #[test]
    fn an_assignment_guarded_by_its_own_value_is_a_short_circuit() {
        let guarded = Node::If {
            condition: Expr::Unary("!", Box::new(Expr::Register(7))),
            then: vec![assign(7, Expr::Register(2))],
            otherwise: Vec::new(),
        };
        let nodes = short_circuits(vec![assign(7, Expr::Register(1)), guarded]);

        let either = Expr::Logical(
            "||",
            Box::new(Expr::Register(1)),
            Box::new(Expr::Register(2)),
        );
        assert_eq!(nodes, [assign(7, either)]);
    }

    /// `r7 = a; if (r7) { r7 = -r7; }`
    #[test]
    fn a_value_that_reads_its_register_is_not_put_before_the_assignment() {
        let negated = Expr::Unary("-", Box::new(Expr::Register(7)));
        let guarded = Node::If {
            condition: Expr::Register(7),
            then: vec![assign(7, negated.clone())],
            otherwise: Vec::new(),
        };
        let first = assign(7, Expr::Opaque("a".into()));

        let kept = Expr::Logical("&&", Box::new(Expr::Register(7)), Box::new(negated));
        assert_eq!(
            short_circuits(vec![first.clone(), guarded]),
            [first, assign(7, kept)]
        );
    }
}
