//! Handler-only state: outer variables `extract` found nothing but handlers touch (`STATE<n>`).

use std::collections::BTreeSet;

use crate::syntax::{Edits, Script};
use oxc::allocator::Allocator;
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::Span;
use oxc::syntax::scope::ScopeFlags;

use crate::lift::names::is_state;

/// Removes the statements that only update state no handler reads.
///
/// The bundle keeps a few strings in outer variables and fixes them up on first use. Once the
/// uses are folded away, the fix-up is all that is left of them.
pub fn drop_unread_updates(bodies: Vec<String>) -> Vec<String> {
    let allocator = Allocator::default();
    let scripts: Result<Vec<Script>, _> = bodies
        .iter()
        .map(|body| Script::parse(&allocator, body))
        .collect();
    // A body that cannot be read might use any state, so nothing is known to be unread.
    let Ok(scripts) = scripts else {
        return bodies;
    };

    let uses: Vec<Uses> = scripts.iter().map(Uses::of).collect();
    let read: BTreeSet<&String> = uses.iter().flat_map(|uses| &uses.read).collect();

    uses.iter()
        .zip(&bodies)
        .map(|(uses, body)| {
            let mut edits = Edits::default();
            for update in &uses.updates {
                if update.names.iter().all(|name| !read.contains(name)) {
                    edits.delete(update.statement);
                }
            }

            edits.apply_all(body).unwrap_or_else(|_| body.clone())
        })
        .collect()
}

/// How one handler body uses state.
struct Uses {
    updates: Vec<Update>,
    /// State named anywhere other than in an update.
    read: BTreeSet<String>,
}

/// A statement that names nothing but state, so all it can change is that state.
struct Update {
    statement: Span,
    names: BTreeSet<String>,
}

impl Uses {
    fn of(script: &Script) -> Self {
        let mut uses = Self {
            updates: Vec::new(),
            read: BTreeSet::new(),
        };

        for statement in &script.program.body {
            let mut named = Named::default();
            named.visit_statement(statement);

            match statement {
                Statement::ExpressionStatement(update) if named.is_state_only() => {
                    uses.updates.push(Update {
                        statement: update.span,
                        names: named.state,
                    })
                }
                _ => uses.read.extend(named.state),
            }
        }

        uses
    }
}

/// What a statement names.
#[derive(Default)]
struct Named {
    state: BTreeSet<String>,
    /// Whether it names anything else: another variable, `this`, or a function of its own.
    has_other: bool,
}

impl Named {
    fn is_state_only(&self) -> bool {
        !self.state.is_empty() && !self.has_other
    }
}

impl<'a> Visit<'a> for Named {
    fn visit_identifier_reference(&mut self, identifier: &IdentifierReference<'a>) {
        if is_state(&identifier.name) {
            self.state.insert(identifier.name.to_string());
        } else {
            self.has_other = true;
        }
    }

    fn visit_this_expression(&mut self, _: &ThisExpression) {
        self.has_other = true;
    }

    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        self.has_other = true;
        walk::walk_function(self, function, flags);
    }

    fn visit_arrow_function_expression(&mut self, arrow: &ArrowFunctionExpression<'a>) {
        self.has_other = true;
        walk::walk_arrow_function_expression(self, arrow);
    }
}

#[cfg(test)]
mod tests {
    use super::drop_unread_updates;

    fn bodies(bodies: &[&str]) -> Vec<String> {
        bodies.iter().map(|body| body.to_string()).collect()
    }

    #[test]
    fn drops_an_update_of_state_nothing_reads() {
        let update = "STATE1&&(STATE0=STATE0.slice(0,STATE0.length-9),STATE1=0);";
        let handlers = bodies(&[&format!("{update}REG[__op0__]=1"), "REG[__op0__]=2"]);
        assert_eq!(
            drop_unread_updates(handlers),
            bodies(&["REG[__op0__]=1", "REG[__op0__]=2"])
        );
    }

    #[test]
    fn keeps_an_update_of_state_another_handler_reads() {
        let handlers = bodies(&[
            "STATE1&&(STATE0=STATE0.slice(1),STATE1=0);",
            "REG[__op0__]=STATE0",
        ]);
        assert_eq!(drop_unread_updates(handlers.clone()), handlers);
    }

    #[test]
    fn keeps_an_update_that_names_anything_else() {
        let handlers = bodies(&["STATE1&&(STATE0=REG[__op0__],STATE1=0);"]);
        assert_eq!(drop_unread_updates(handlers.clone()), handlers);
    }
}
