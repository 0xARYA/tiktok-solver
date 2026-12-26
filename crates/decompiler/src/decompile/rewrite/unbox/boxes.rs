//! Every box variable of a program, grouped with the variables that hold copies of it.

use std::collections::BTreeMap;

use crate::syntax::Script;
use oxc::semantic::{NodeId, SymbolId};

use super::initialization::{is_repeated, precedes_inner_calls};
use super::uses::{Use, is_box, uses_of};

/// A box and every variable that holds a copy of it.
pub struct Group {
    owner: SymbolId,
    /// The owner included.
    pub members: Vec<SymbolId>,
}

pub struct Boxes<'a> {
    pub uses: BTreeMap<SymbolId, Vec<Use<'a>>>,
    /// For each box variable, the variable whose box it holds; `None` when that cannot be told.
    pub owners: BTreeMap<SymbolId, Option<SymbolId>>,
}

impl<'a> Boxes<'a> {
    pub fn find(script: &Script<'a>) -> Self {
        let uses: BTreeMap<SymbolId, Vec<Use>> = script
            .semantic
            .scoping()
            .symbol_ids()
            .filter(|symbol| is_box(script, *symbol))
            .map(|symbol| (symbol, uses_of(script, symbol)))
            .collect();
        let owners = uses
            .keys()
            .map(|symbol| (*symbol, owner(&uses, *symbol)))
            .collect();
        Self { uses, owners }
    }

    pub fn groups(&self) -> Vec<Group> {
        let mut members: BTreeMap<SymbolId, Vec<SymbolId>> = BTreeMap::new();
        for (symbol, owner) in &self.owners {
            if let Some(owner) = owner {
                members.entry(*owner).or_default().push(*symbol);
            }
        }

        members
            .into_iter()
            .map(|(owner, members)| Group { owner, members })
            .collect()
    }

    /// The plain variable for a group, when it can be unboxed.
    pub fn variable(&self, script: &Script, group: &Group) -> Option<String> {
        let has_copies = group.members.len() > 1;
        if self.needs_its_box(group) || (has_copies && !self.copies_stay_current(script, group)) {
            return None;
        }

        let name = script.semantic.scoping().symbol_name(group.owner);
        Some(format!("v{}", &name[1..]))
    }

    /// Whether the box itself is observed: passed around, made by a copy,
    /// or copied by a variable that could not be traced to one owner.
    fn needs_its_box(&self, group: &Group) -> bool {
        let is_observed_by_member = group.members.iter().any(|member| {
            self.uses[member].iter().any(|usage| match usage {
                Use::Escape => true,
                Use::Creation { .. } => *member != group.owner,
                _ => false,
            })
        });
        let is_copied_untraced = self.owners.iter().any(|(symbol, owner)| {
            owner.is_none()
                && self.uses[symbol]
                    .iter()
                    .filter_map(Use::copied_from)
                    .any(|of| group.members.contains(&of))
        });
        is_observed_by_member || is_copied_untraced
    }

    /// Native handlers read a box through its register each time, so replacing it changes nothing
    /// for them. A copy taken by a bytecode function is different: it must not outlive its box.
    fn copies_stay_current(&self, script: &Script, group: &Group) -> bool {
        let mut creations: Vec<NodeId> = self.uses[&group.owner]
            .iter()
            .filter_map(Use::creation)
            .collect();
        creations.sort();

        let is_made_in_loop = creations
            .iter()
            .any(|creation| is_repeated(script, *creation));
        let is_replaced_safely = creations
            .iter()
            .skip(1)
            .all(|creation| precedes_inner_calls(script, *creation));
        !is_made_in_loop && is_replaced_safely
    }
}

/// Follows copies back to the variable that owns the box.
fn owner(uses: &BTreeMap<SymbolId, Vec<Use>>, symbol: SymbolId) -> Option<SymbolId> {
    let mut owner = symbol;
    // Copies that go round in a circle have no owner; the bound ends the search.
    for _ in 0..uses.len() {
        let mut copied = uses[&owner].iter().filter_map(Use::copied_from);
        match (copied.next(), copied.next()) {
            (None, _) => return Some(owner),
            (Some(of), None) => owner = of,
            (Some(_), Some(_)) => return None,
        }
    }
    None
}
