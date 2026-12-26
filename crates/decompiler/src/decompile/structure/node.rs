use crate::decompile::ir::{Expr, Stmt};

/// A piece of structured code.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Statement(Stmt),
    If {
        condition: Expr,
        then: Vec<Node>,
        otherwise: Vec<Node>,
    },
    While {
        label: String,
        condition: Expr,
        body: Vec<Node>,
    },
    /// `for (init; condition; update)`
    For {
        label: String,
        init: Stmt,
        condition: Expr,
        update: Stmt,
        body: Vec<Node>,
    },
    /// `for (;;)`: left only by a jump.
    Loop {
        label: String,
        body: Vec<Node>,
    },
    /// A labeled block: `break label` continues after it.
    Block {
        label: String,
        body: Vec<Node>,
    },
    /// `try { body } catch { handler }`
    Try {
        body: Vec<Node>,
        handler: Vec<Node>,
    },
    /// `try { body } finally { finalizer }`
    Finally {
        body: Vec<Node>,
        finalizer: Vec<Node>,
    },
    Break(String),
    Continue(String),
    Return(Expr),
    Throw(Expr),
}

impl Node {
    /// The expressions the node evaluates itself, not counting those of nested nodes.
    pub fn expressions(&self) -> Vec<&Expr> {
        match self {
            Node::Statement(statement) => statement.expressions(),
            Node::If { condition, .. } | Node::While { condition, .. } => vec![condition],
            Node::For {
                init,
                condition,
                update,
                ..
            } => {
                let mut expressions = init.expressions();
                expressions.push(condition);
                expressions.extend(update.expressions());
                expressions
            }
            Node::Return(value) | Node::Throw(value) => vec![value],
            _ => Vec::new(),
        }
    }

    /// The lists of nodes directly inside the node, in source order.
    pub fn bodies(&self) -> Vec<&Vec<Node>> {
        match self {
            Node::If {
                then: first,
                otherwise: second,
                ..
            }
            | Node::Try {
                body: first,
                handler: second,
            }
            | Node::Finally {
                body: first,
                finalizer: second,
            } => vec![first, second],
            Node::While { body, .. }
            | Node::For { body, .. }
            | Node::Loop { body, .. }
            | Node::Block { body, .. } => vec![body],
            _ => Vec::new(),
        }
    }

    pub fn bodies_mut(&mut self) -> Vec<&mut Vec<Node>> {
        match self {
            Node::If {
                then: first,
                otherwise: second,
                ..
            }
            | Node::Try {
                body: first,
                handler: second,
            }
            | Node::Finally {
                body: first,
                finalizer: second,
            } => vec![first, second],
            Node::While { body, .. }
            | Node::For { body, .. }
            | Node::Loop { body, .. }
            | Node::Block { body, .. } => vec![body],
            _ => Vec::new(),
        }
    }

    /// The node with every list of nodes directly inside it changed.
    pub fn map_bodies(mut self, change: impl Fn(Vec<Node>) -> Vec<Node>) -> Self {
        for body in self.bodies_mut() {
            *body = change(std::mem::take(body));
        }
        self
    }
}
