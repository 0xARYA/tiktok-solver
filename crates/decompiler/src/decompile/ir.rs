//! Expressions and statements of a bytecode function, between operations and JavaScript text.

use std::collections::BTreeSet;

/// The variable a `catch` clause leaves the caught value in for its handler to pick up.
pub const CAUGHT: &str = "caught";

/// A JavaScript expression over registers.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// An unboxed register, private to its function.
    Register(u32),
    /// A constant: a string, number or keyword literal.
    Literal(String),
    /// A property of the global object, looked up by name; a missing one throws.
    Global(String),
    /// The value the enclosing function's last `catch` clause caught.
    Caught,
    /// Text printed as is and never looked into, such as a boxed register read.
    Opaque(String),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `left && right` or `left || right`: the right side runs only when the left does not decide.
    Logical(&'static str, Box<Expr>, Box<Expr>),
    /// `test ? then : otherwise`
    Conditional(Box<Expr>, Box<Expr>, Box<Expr>),
    Member(Box<Expr>, Box<Expr>),
    /// `callee.call(receiver, ...arguments)`
    Call {
        callee: Box<Expr>,
        receiver: Box<Expr>,
        arguments: Vec<Expr>,
    },
    /// `callee.apply(receiver, list)`
    Apply {
        callee: Box<Expr>,
        receiver: Box<Expr>,
        list: Box<Expr>,
    },
    New {
        constructor: Box<Expr>,
        arguments: Vec<Expr>,
    },
    /// `object[key](...arguments)` with `object` evaluated once.
    Method {
        object: Box<Expr>,
        key: Box<Expr>,
        arguments: Vec<Expr>,
    },
    /// The function at this entry address, as a value.
    Closure(u32),
    /// `{ key: value, ... }`
    Object(Vec<(Expr, Expr)>),
    /// `[element, ...]`
    Array(Vec<Expr>),
    /// A call of one of the runtime helpers.
    Helper(&'static str, Vec<Expr>),
    /// `array.push(element)`, the dispatcher's own append: unlike a method call, it looks nothing up
    /// between the array and the element.
    Append(Box<Expr>, Box<Expr>),
    /// `{ v: initial }`: a new box for a register that inner functions share.
    NewBox(Box<Expr>),
    /// `place++` or `place--`: reads the place, then changes it.
    PostUpdate(&'static str, Box<Expr>),
}

/// The direct subexpressions of `$expression`, in the order JavaScript evaluates them: `&Expr`s from
/// a shared borrow, `&mut Expr`s from a mutable one.
macro_rules! children {
    ($expression:expr, $child:ty) => {{
        let children: Vec<$child> = match $expression {
            Expr::Register(_)
            | Expr::Literal(_)
            | Expr::Global(_)
            | Expr::Caught
            | Expr::Closure(_)
            | Expr::Opaque(_) => Vec::new(),
            Expr::Unary(_, operand) | Expr::NewBox(operand) | Expr::PostUpdate(_, operand) => {
                vec![operand]
            }
            Expr::Binary(_, left, right)
            | Expr::Logical(_, left, right)
            | Expr::Member(left, right)
            | Expr::Append(left, right) => vec![left, right],
            Expr::Conditional(test, then, otherwise) => vec![test, then, otherwise],
            Expr::Apply {
                callee,
                receiver,
                list,
            } => vec![callee, receiver, list],
            Expr::Object(properties) => properties
                .into_iter()
                .flat_map(|(key, value)| [key, value])
                .collect(),
            Expr::Array(elements) | Expr::Helper(_, elements) => elements.into_iter().collect(),

            Expr::New {
                constructor,
                arguments,
            } => {
                let mut children: Vec<$child> = vec![constructor];
                children.extend(arguments);
                children
            }

            Expr::Call {
                callee: first,
                receiver: second,
                arguments,
            }
            | Expr::Method {
                object: first,
                key: second,
                arguments,
            } => {
                let mut children: Vec<$child> = vec![first, second];
                children.extend(arguments);
                children
            }
        };
        children
    }};
}

impl Expr {
    pub fn undefined() -> Self {
        Expr::Literal("undefined".into())
    }

    pub fn children(&self) -> Vec<&Expr> {
        children!(self, &Expr)
    }

    pub fn children_mut(&mut self) -> Vec<&mut Expr> {
        children!(self, &mut Expr)
    }

    /// The expression and everything inside it, each before its own parts.
    pub fn subtree(&self) -> impl Iterator<Item = &Expr> {
        let mut pending = vec![self];
        std::iter::from_fn(move || {
            let expression = pending.pop()?;
            pending.extend(expression.children().into_iter().rev());
            Some(expression)
        })
    }

    /// Whether the value is new and its own each time: a function, or a literal of registers,
    /// constants and other such values. Making one has no effect and nothing can change it
    /// before it is first used, so when it is made does not matter.
    pub fn is_fresh(&self) -> bool {
        match self {
            Expr::Closure(_) => true,
            Expr::Object(_) | Expr::Array(_) => self.children().into_iter().all(|child| {
                matches!(child, Expr::Register(_) | Expr::Literal(_) | Expr::Caught)
                    || child.is_fresh()
            }),
            _ => false,
        }
    }

    /// Whether evaluating it does nothing but produce a value: a variable read, a constant,
    /// or a fresh value. `Opaque` is only ever a read of one of the function's own variables.
    pub fn is_effect_free(&self) -> bool {
        let is_read = matches!(
            self,
            Expr::Register(_) | Expr::Literal(_) | Expr::Caught | Expr::Opaque(_)
        );
        is_read || self.is_fresh()
    }

    /// Whether evaluating the expression reads the register.
    pub fn reads(&self, register: u32) -> bool {
        self.subtree()
            .any(|expression| *expression == Expr::Register(register))
    }

    /// Every register the expression reads, once per read.
    pub fn registers(&self, into: &mut Vec<u32>) {
        into.extend(self.subtree().filter_map(|expression| match expression {
            Expr::Register(register) => Some(*register),
            _ => None,
        }));
    }

    /// The registers the expression changes in place.
    fn updated(&self) -> impl Iterator<Item = u32> {
        self.subtree().filter_map(|expression| match expression {
            Expr::PostUpdate(_, place) => match **place {
                Expr::Register(register) => Some(register),
                _ => None,
            },
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Assign {
        register: u32,
        value: Expr,
    },
    /// A write to a boxed register or a property.
    Store {
        target: Expr,
        value: Expr,
    },
    Evaluate(Expr),
    /// The protected region opened by the innermost `Try` ends here. Always first in its block.
    LeaveTry,
    /// JavaScript `lift` passed through as written. It names no register.
    Verbatim(String),
}

impl Stmt {
    /// The expressions the statement evaluates, in order. A store evaluates the object and the key
    /// of its target, not the target itself.
    pub fn expressions(&self) -> Vec<&Expr> {
        match self {
            Stmt::Assign { value, .. } | Stmt::Evaluate(value) => vec![value],
            Stmt::Store { target, value } => {
                let mut expressions = target.children();
                expressions.push(value);
                expressions
            }
            Stmt::LeaveTry | Stmt::Verbatim(_) => Vec::new(),
        }
    }

    pub fn expressions_mut(&mut self) -> Vec<&mut Expr> {
        match self {
            Stmt::Assign { value, .. } | Stmt::Evaluate(value) => vec![value],
            Stmt::Store { target, value } => {
                let mut expressions = target.children_mut();
                expressions.push(value);
                expressions
            }
            Stmt::LeaveTry | Stmt::Verbatim(_) => Vec::new(),
        }
    }

    /// The register the statement assigns.
    pub fn defined(&self) -> Option<u32> {
        match self {
            Stmt::Assign { register, .. } => Some(*register),
            _ => None,
        }
    }

    /// The registers the statement reads, once per read.
    pub fn used(&self) -> Vec<u32> {
        let mut registers = Vec::new();
        for expression in self.expressions() {
            expression.registers(&mut registers);
        }
        registers
    }

    /// The registers the statement changes in place, as `r++` does.
    pub fn updated(&self) -> BTreeSet<u32> {
        self.expressions()
            .into_iter()
            .flat_map(Expr::updated)
            .collect()
    }

    /// The registers the statement assigns or changes in place.
    pub fn written(&self) -> BTreeSet<u32> {
        let mut registers = self.updated();
        registers.extend(self.defined());
        registers
    }
}

/// How a basic block ends.
#[derive(Debug, Clone, PartialEq)]
pub enum Terminator {
    Jump(u32),
    Branch {
        condition: Expr,
        taken: u32,
        otherwise: u32,
    },
    Return(Expr),
    Throw(Expr),
    /// Opens a protected region at `body`; an exception inside it continues at `handler`.
    /// With `finally`, the handler is a finalizer that every way out of the region runs.
    Try {
        body: u32,
        handler: u32,
        finally: bool,
    },
    /// The end of a finalizer: whatever was leaving the region resumes, or control goes on to `next`.
    EndFinally {
        next: u32,
    },
}

impl Terminator {
    pub fn expression(&self) -> Option<&Expr> {
        match self {
            Terminator::Branch { condition, .. } => Some(condition),
            Terminator::Return(value) | Terminator::Throw(value) => Some(value),
            Terminator::Jump(_) | Terminator::Try { .. } | Terminator::EndFinally { .. } => None,
        }
    }

    pub fn expression_mut(&mut self) -> Option<&mut Expr> {
        match self {
            Terminator::Branch { condition, .. } => Some(condition),
            Terminator::Return(value) | Terminator::Throw(value) => Some(value),
            Terminator::Jump(_) | Terminator::Try { .. } | Terminator::EndFinally { .. } => None,
        }
    }

    /// The registers the terminator reads, once per read.
    pub fn used(&self) -> Vec<u32> {
        let mut registers = Vec::new();
        if let Some(expression) = self.expression() {
            expression.registers(&mut registers);
        }
        registers
    }

    /// The registers the terminator changes in place, as `r++` does.
    pub fn updated(&self) -> BTreeSet<u32> {
        self.expression()
            .into_iter()
            .flat_map(Expr::updated)
            .collect()
    }

    pub fn successors(&self) -> Vec<u32> {
        match self {
            Terminator::Jump(target) | Terminator::EndFinally { next: target } => vec![*target],
            Terminator::Branch {
                taken, otherwise, ..
            } => vec![*taken, *otherwise],
            Terminator::Return(_) | Terminator::Throw(_) => Vec::new(),
            Terminator::Try { body, handler, .. } => vec![*body, *handler],
        }
    }
}
