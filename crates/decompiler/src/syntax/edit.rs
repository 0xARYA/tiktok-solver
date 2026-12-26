use oxc::ast::ast::VariableDeclaration;
use oxc::span::Span;

use crate::error::{Error, Result};

/// Text replacements collected against one source and applied together.
#[derive(Default)]
pub struct Edits {
    replacements: Vec<(Span, String)>,
}

impl Edits {
    pub fn replace(&mut self, span: Span, text: impl Into<String>) {
        self.replacements.push((span, text.into()));
    }

    /// Takes over the replacements of another set.
    pub fn extend(&mut self, other: Edits) {
        self.replacements.extend(other.replacements);
    }

    pub fn delete(&mut self, span: Span) {
        self.replace(span, "");
    }

    /// Whether an existing replacement already rewrites all of `span`.
    pub fn covers(&self, span: Span) -> bool {
        self.replacements
            .iter()
            .any(|(replaced, _)| replaced.contains_inclusive(span))
    }

    /// Deletes the flagged items of a comma-separated list along with their commas.
    /// Returns `false`, deleting nothing, when every item is flagged: the caller removes the list.
    pub fn remove_items(&mut self, items: &[Span], removed: &[bool]) -> bool {
        let Some(last_kept) = removed.iter().rposition(|removed| !removed) else {
            return false;
        };

        for index in (0..last_kept).filter(|index| removed[*index]) {
            self.delete(Span::new(items[index].start, items[index + 1].start));
        }
        if let Some(last) = items.last().filter(|_| last_kept + 1 < items.len()) {
            self.delete(Span::new(items[last_kept].end, last.end));
        }

        true
    }

    /// Deletes the flagged declarators, and the whole declaration when none remain.
    pub fn remove_declarators(&mut self, declaration: &VariableDeclaration, removed: &[bool]) {
        let declarators: Vec<Span> = declaration
            .declarations
            .iter()
            .map(|declarator| declarator.span)
            .collect();

        if !self.remove_items(&declarators, removed) {
            self.delete(declaration.span);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.replacements.is_empty()
    }

    /// Returns the whole source with every replacement applied.
    pub fn apply_all(self, source: &str) -> Result<String> {
        self.apply(source, Span::new(0, source.len() as u32))
    }

    /// Returns the text of `within` with every replacement applied.
    pub fn apply(mut self, source: &str, within: Span) -> Result<String> {
        self.replacements
            .sort_by_key(|(span, _)| (span.start, span.end));

        let mut output = String::with_capacity(within.size() as usize);
        let mut cursor = within.start;

        for (span, text) in &self.replacements {
            if span.start < cursor || span.end > within.end {
                return Err(Error::OverlappingEdits);
            }

            output.push_str(&source[cursor as usize..span.start as usize]);
            output.push_str(text);
            cursor = span.end;
        }
        output.push_str(&source[cursor as usize..within.end as usize]);

        Ok(output)
    }
}
