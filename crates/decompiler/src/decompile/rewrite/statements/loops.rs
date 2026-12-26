//! Loops: braces around the body, `while` for a `for` that only tests, and a head that declares
//! only what the loop steps.

use oxc::ast::ast::*;
use oxc::span::{GetSpan, Span};

use super::Unpack;

impl<'a> Unpack<'_, 'a> {
    /// A declaration hoisted from the head of a labeled loop goes in front of the label.
    pub(super) fn labeled(&self, labeled: &LabeledStatement<'a>) -> Option<String> {
        if let Some((hoisted, labeled)) = self.hoisted_from_label(labeled) {
            return Some(format!("{hoisted} {labeled}"));
        }

        let body = self.written_out(&labeled.body)?;
        Some(format!("{}: {body}", labeled.label.name))
    }

    /// A loop can have several labels.
    fn hoisted_from_label(&self, labeled: &LabeledStatement<'a>) -> Option<(String, String)> {
        let (hoisted, looping) = match &labeled.body {
            Statement::ForStatement(looping) => self.hoisted_from_head(looping)?,
            Statement::LabeledStatement(inner) => self.hoisted_from_label(inner)?,
            _ => return None,
        };
        Some((hoisted, format!("{}: {looping}", labeled.label.name)))
    }

    pub(super) fn for_loop(&self, looping: &ForStatement) -> Option<String> {
        if let Some((hoisted, looping)) = self.hoisted_from_head(looping) {
            return Some(format!("{hoisted} {looping}"));
        }

        if let Some(test) = &looping.test
            && looping.init.is_none()
            && looping.update.is_none()
        {
            let body = self.text(&looping.body);
            let body = if needs_braces(&looping.body) {
                format!("{{ {body} }}")
            } else {
                body.to_string()
            };
            return Some(format!("while ({}) {body}", self.text(test)));
        }

        self.with_braces(looping.span, &looping.body)
    }

    /// The loop with braces around its body, when that has none.
    pub(super) fn with_braces(&self, looping: Span, body: &Statement) -> Option<String> {
        if !needs_braces(body) {
            return None;
        }

        let body = body.span();
        let head = self.script.text(Span::new(looping.start, body.start));
        let tail = self.script.text(Span::new(body.end, looping.end));
        Some(format!("{head}{{ {} }}{tail}", self.script.text(body)))
    }

    /// `for (var t = a, i = 0; i < n; i++)` is `var t = a; for (var i = 0; i < n; i++)`: the
    /// leading declarations of the head as statements, and the loop without them. Only those in
    /// front of the first one the update names move, so they still run first.
    fn hoisted_from_head(&self, looping: &ForStatement) -> Option<(String, String)> {
        let Some(ForStatementInit::VariableDeclaration(declaration)) = &looping.init else {
            return None;
        };
        let update = looping
            .update
            .as_ref()
            .map_or("", |update| self.text(update));
        let stepped: Vec<&str> = update
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
            .collect();

        let declarators = declaration.declarations.as_slice();
        let hoisted_count = declarators
            .iter()
            .take_while(|declarator| !stepped.contains(&self.text(&declarator.id)))
            .count();
        if hoisted_count == 0 || !declaration.kind.is_var() {
            return None;
        }
        let (hoisted, kept) = declarators.split_at(hoisted_count);

        let hoisted: Vec<String> = hoisted
            .iter()
            .map(|declarator| format!("var {};", self.text(declarator)))
            .collect();
        let kept: Vec<&str> = kept
            .iter()
            .map(|declarator| self.text(declarator))
            .collect();
        let head = if kept.is_empty() {
            String::new()
        } else {
            format!("var {}", kept.join(", "))
        };

        let after_head = Span::new(declaration.span.end, looping.span.end);
        let looping = format!("for ({head}{}", self.script.text(after_head));
        Some((hoisted.join(" "), looping))
    }
}

fn needs_braces(body: &Statement) -> bool {
    !matches!(
        body,
        Statement::BlockStatement(_) | Statement::EmptyStatement(_)
    )
}
