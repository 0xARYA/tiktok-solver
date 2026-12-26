use crate::extract::Role;
use crate::syntax::{Edits, Script, is_named};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::{GetSpan, Span};

use crate::lift::names::DECRYPTED;

/// Folds the decrypt-and-memoize idiom into `STR[cipher][key]`, and drops the
/// `if (!(name in GLOBAL)) throw new ReferenceError(...)` guard that precedes a global read.
pub fn fold(script: &Script) -> Edits {
    let mut folder = Folder {
        script,
        edits: Edits::default(),
        memo: None,
    };
    folder.visit_program(script.program);

    let Some(memo) = folder.memo else {
        return folder.edits;
    };
    let mut reads = CacheReads {
        script,
        memo,
        edits: folder.edits,
    };
    reads.visit_program(script.program);
    reads.edits
}

/// `CACHE[key] || (CACHE[key] = decrypt(STRINGS[cipher], STRINGS[key]))`
struct Memo<'a> {
    span: Span,
    key: &'a str,
    decrypted: String,
}

struct Folder<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
    memo: Option<Memo<'a>>,
}

impl<'a> Folder<'_, 'a> {
    fn memo(&self, expression: &Expression<'a>) -> Option<Memo<'a>> {
        let Expression::LogicalExpression(logical) = expression else {
            return None;
        };
        let Expression::AssignmentExpression(store) = &logical.right else {
            return None;
        };
        let AssignmentTarget::ComputedMemberExpression(stored) = &store.left else {
            return None;
        };
        let Expression::CallExpression(call) = &store.right else {
            return None;
        };
        let [cipher_argument, key_argument] = call.arguments.as_slice() else {
            return None;
        };

        let cached = index_into(&logical.left, Role::Cache)?;
        let key = self.script.text(cached.span());
        let is_same_slot = is_named(&stored.object, Role::Cache.name())
            && self.script.text(stored.expression.span()) == key;
        let is_decrypted =
            logical.operator == LogicalOperator::Or && is_named(&call.callee, Role::Decrypt.name());
        if !is_same_slot || !is_decrypted {
            return None;
        }

        let cipher = index_into(cipher_argument.as_expression()?, Role::Strings)?;
        let cipher = self.script.text(cipher.span());
        let decryption_key = index_into(key_argument.as_expression()?, Role::Strings)?;
        let decryption_key = self.script.text(decryption_key.span());
        Some(Memo {
            span: logical.span,
            key,
            decrypted: format!("{DECRYPTED}[{cipher}][{decryption_key}]"),
        })
    }

    /// Remembers the first memo there is. Returns whether the expression was it.
    fn take_memo(&mut self, expression: &Expression<'a>) -> bool {
        if self.memo.is_some() {
            return false;
        }

        self.memo = self.memo(expression);
        self.memo.is_some()
    }
}

impl<'a> Visit<'a> for Folder<'_, 'a> {
    fn visit_expression_statement(&mut self, statement: &ExpressionStatement<'a>) {
        if self.take_memo(&statement.expression) {
            self.edits.delete(statement.span);
            return;
        }

        walk::walk_expression_statement(self, statement);
    }

    fn visit_sequence_expression(&mut self, sequence: &SequenceExpression<'a>) {
        let mut spans = Vec::new();
        let mut removed = Vec::new();
        for expression in &sequence.expressions {
            spans.push(expression.span());
            removed.push(self.take_memo(expression));
        }

        self.edits.remove_items(&spans, &removed);
        walk::walk_sequence_expression(self, sequence);
    }

    fn visit_if_statement(&mut self, statement: &IfStatement<'a>) {
        if is_global_guard(statement) {
            self.edits.delete(statement.span);
            return;
        }

        walk::walk_if_statement(self, statement);
    }
}

struct CacheReads<'s, 'a> {
    script: &'s Script<'a>,
    memo: Memo<'a>,
    edits: Edits,
}

impl<'a> Visit<'a> for CacheReads<'_, 'a> {
    fn visit_computed_member_expression(&mut self, member: &ComputedMemberExpression<'a>) {
        let is_in_memo = self.memo.span.contains_inclusive(member.span);
        let is_same_key = is_named(&member.object, Role::Cache.name())
            && self.script.text(member.expression.span()) == self.memo.key;

        if is_same_key && !is_in_memo {
            self.edits.replace(member.span, self.memo.decrypted.clone());
        }

        walk::walk_computed_member_expression(self, member);
    }
}

/// `pool[index]` gives the index.
fn index_into<'e, 'a>(expression: &'e Expression<'a>, pool: Role) -> Option<&'e Expression<'a>> {
    match expression {
        Expression::ComputedMemberExpression(member) if is_named(&member.object, pool.name()) => {
            Some(&member.expression)
        }
        _ => None,
    }
}

/// `if (!(name in GLOBAL)) throw ...`, unless the test is also what gives the name its value.
fn is_global_guard(statement: &IfStatement) -> bool {
    let Expression::UnaryExpression(negation) = &statement.test else {
        return false;
    };
    let Expression::BinaryExpression(membership) = &negation.argument else {
        return false;
    };

    matches!(statement.consequent, Statement::ThrowStatement(_))
        && statement.alternate.is_none()
        && membership.operator == BinaryOperator::In
        && !matches!(membership.left, Expression::AssignmentExpression(_))
        && is_named(&membership.right, Role::Global.name())
}

#[cfg(test)]
mod tests {
    use super::fold;
    use crate::lift::simplify::run;

    #[test]
    fn folds_memo_keyed_by_cipher() {
        let body = r#"CACHE[STRINGS[__op0__]]||(CACHE[STRINGS[__op0__]]=decrypt(STRINGS[__op0__],STRINGS[__op1__]));REG[__op2__]=CACHE[STRINGS[__op0__]]"#;
        assert_eq!(
            run(fold, body).as_deref(),
            Some("REG[__op2__]=STR[__op0__][__op1__]")
        );
    }

    #[test]
    fn drops_global_guard() {
        let body = r#"if(!(STR[__op0__][__op1__] in GLOBAL))throw new ReferenceError(STR[__op0__][__op1__]+" is not defined");REG[__op2__]=GLOBAL[STR[__op0__][__op1__]]"#;
        assert_eq!(
            run(fold, body).as_deref(),
            Some("REG[__op2__]=GLOBAL[STR[__op0__][__op1__]]")
        );
    }
}
