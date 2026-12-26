//! JavaScript text for structured code. Every operand is parenthesized here; the text is then
//! parsed and printed by oxc (see [`crate::syntax::format`]), which decides the parentheses and the layout.

mod expressions;
mod names;
mod registers;

use std::collections::BTreeSet;

use crate::decompile::ir::{CAUGHT, Expr, Stmt};
use crate::decompile::structure::Node;
use crate::decompile::tidy::uses_label;

pub use registers::Registers;

pub struct Printer<'a> {
    pub registers: &'a Registers,
    /// Functions created more than once per call of their parent: each creation is its own object.
    pub repeated_closures: &'a BTreeSet<u32>,
    /// Whether each `catch` clause names the caught value itself, with no variable to hold it.
    pub catch_parameter: bool,
}

impl Printer<'_> {
    /// Structured code, one statement per line.
    pub fn nodes(&self, nodes: &[Node]) -> String {
        nodes
            .iter()
            .map(|node| self.node(node))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn node(&self, node: &Node) -> String {
        match node {
            Node::Statement(statement) => self.statement(statement),
            Node::If {
                condition,
                then,
                otherwise,
            } => self.conditional(condition, then, otherwise),
            Node::While {
                label,
                condition,
                body,
            } => {
                let head = format!("while ({})", self.expression(condition));
                self.labeled(label, &head, body)
            }

            Node::For {
                label,
                init,
                condition,
                update,
                body,
            } => {
                let clause = |statement: &Stmt| {
                    let text = self.statement(statement);
                    text.trim_end_matches(';').to_string()
                };
                let head = format!(
                    "for ({}; {}; {})",
                    clause(init),
                    self.expression(condition),
                    clause(update)
                );
                self.labeled(label, &head, body)
            }

            Node::Loop { label, body } => self.labeled(label, "for (;;)", body),
            Node::Block { label, body } => format!("{label}: {}", self.braced(body)),
            Node::Try { body, handler } if self.catch_parameter => {
                format!(
                    "try {} catch ({CAUGHT}) {}",
                    self.braced(body),
                    self.braced(handler)
                )
            }
            Node::Try { body, handler } => {
                format!(
                    "try {} catch (error) {{\n{CAUGHT} = error;\n{}\n}}",
                    self.braced(body),
                    self.nodes(handler)
                )
            }
            Node::Finally { body, finalizer } => {
                format!(
                    "try {} finally {}",
                    self.braced(body),
                    self.braced(finalizer)
                )
            }
            Node::Break(label) => jump("break", label),
            Node::Continue(label) => jump("continue", label),
            Node::Return(value) => format!("return {};", self.expression(value)),
            Node::Throw(value) => format!("throw {};", self.expression(value)),
        }
    }

    fn statement(&self, statement: &Stmt) -> String {
        match statement {
            Stmt::Assign { register, value } => {
                let name = self.registers.name(*register);
                format!("{name} = {};", self.expression(value))
            }
            Stmt::Store { target, value } => {
                format!("{} = {};", self.expression(target), self.expression(value))
            }
            Stmt::Evaluate(expression) => format!("({});", self.expression(expression)),
            Stmt::LeaveTry => String::new(),
            Stmt::Verbatim(source) => format!("{};", source.trim_end_matches(';')),
        }
    }

    fn braced(&self, nodes: &[Node]) -> String {
        format!("{{\n{}\n}}", self.nodes(nodes))
    }

    /// A loop, with its label only when something inside names it.
    fn labeled(&self, label: &str, head: &str, body: &[Node]) -> String {
        let prefix = if uses_label(body, label) {
            format!("{label}: ")
        } else {
            String::new()
        };
        format!("{prefix}{head} {}", self.braced(body))
    }

    fn conditional(&self, condition: &Expr, then: &[Node], otherwise: &[Node]) -> String {
        let head = format!("if ({}) {}", self.expression(condition), self.braced(then));
        match otherwise {
            [] => head,
            [chained @ Node::If { .. }] => format!("{head} else {}", self.node(chained)),
            otherwise => format!("{head} else {}", self.braced(otherwise)),
        }
    }
}

/// `break`/`continue`, with a label only when the jump names an outer loop or a block.
fn jump(keyword: &str, label: &str) -> String {
    if label.is_empty() {
        format!("{keyword};")
    } else {
        format!("{keyword} {label};")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::syntax::format;

    use super::{Printer, Registers};
    use crate::decompile::ir::Expr;

    fn print(expression: &Expr) -> String {
        let printer = Printer {
            registers: &Registers::default(),
            repeated_closures: &BTreeSet::new(),
            catch_parameter: true,
        };
        let statement = format(&format!("x = {};", printer.expression(expression))).unwrap();
        let printed = statement.trim().strip_prefix("x = ").unwrap();
        printed.trim_end_matches(';').to_string()
    }

    fn member(key: &str) -> Expr {
        let object = Expr::Register(9);
        Expr::Member(Box::new(object), Box::new(Expr::Literal(key.into())))
    }

    #[test]
    fn writes_a_key_as_a_name_only_when_it_can_be_one() {
        assert_eq!(print(&member("\"userAgent\"")), "r9.userAgent");
        assert_eq!(print(&member("\"not-a-name\"")), "r9[\"not-a-name\"]");
        assert_eq!(print(&member("\"class\"")), "r9[\"class\"]");
    }

    #[test]
    fn keeps_an_explicit_receiver_when_a_bare_call_would_bind_one() {
        let call = Expr::Call {
            callee: Box::new(member("\"run\"")),
            receiver: Box::new(Expr::undefined()),
            arguments: vec![],
        };
        assert_eq!(print(&call), "r9.run.call(undefined)");
    }

    #[test]
    fn writes_a_global_by_name_only_when_nothing_can_shadow_it() {
        assert_eq!(print(&Expr::Global("navigator".into())), "navigator");
        assert_eq!(print(&Expr::Global("r7".into())), "vm_lookup(\"r7\")");
        assert_eq!(print(&Expr::Global("eval".into())), "vm_lookup(\"eval\")");
        assert_eq!(print(&Expr::Global("$".into())), "vm_lookup(\"$\")");
    }
}
