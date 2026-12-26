//! Names a native body shares with the functions nested in it.

use std::collections::BTreeSet;

use crate::syntax::Script;
use oxc::allocator::Allocator;

use super::rewriter::Rewriter;

impl Rewriter<'_, '_> {
    /// Gives every top-level local whose name is in `captured` a name unique to this function.
    pub fn rename_locals(&mut self, captured: &BTreeSet<String>) {
        let semantic = &self.script.semantic;
        let scoping = semantic.scoping();

        for symbol in scoping.get_bindings(scoping.root_scope_id()).values() {
            let name = scoping.symbol_name(*symbol);
            if !captured.contains(name) {
                continue;
            }

            let redeclarations = scoping.symbol_redeclarations(*symbol).iter();
            let references = scoping.get_resolved_references(*symbol);
            let mut uses = BTreeSet::from([scoping.symbol_span(*symbol)]);
            uses.extend(redeclarations.map(|again| again.span));
            uses.extend(references.map(|reference| semantic.reference_span(reference)));

            let renamed = format!("{name}${}", self.scope.function.index);
            for span in uses {
                // A use inside code that is already being replaced goes away with it.
                if !self.edits.covers(span) {
                    self.edits.replace(span, renamed.clone());
                }
            }
        }
    }
}

/// Names the source reads or writes without declaring: what it expects its surroundings to provide.
pub fn free_names(source: &str) -> BTreeSet<String> {
    let allocator = Allocator::default();
    let Ok(script) = Script::parse(&allocator, source) else {
        return BTreeSet::new();
    };

    let undeclared = script.semantic.scoping().root_unresolved_references();
    undeclared.keys().map(|name| name.to_string()).collect()
}
