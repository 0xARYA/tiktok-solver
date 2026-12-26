//! Calls made for their effect: pushes, try frames, pending completions.

use crate::extract::Role;
use crate::lift::names::{FRAME_PENDING, FRAME_TRIES};
use crate::syntax::is_named;
use oxc::ast::ast::*;

use super::Splitter;
use super::values::expressions;
use crate::lift::machine::Operation;
use crate::lift::mnemonic::Mnemonic;
use crate::lift::operand::Operand;
use crate::lift::patterns::{is_frame_property, property};

impl Splitter<'_, '_> {
    pub(super) fn effect(&self, call: &CallExpression) -> Option<Operation> {
        if is_named(&call.callee, Role::Unwind.name()) {
            return Some(Operation::new(Mnemonic::Unwind, vec![]));
        }

        let Expression::StaticMemberExpression(callee) = &call.callee else {
            return None;
        };
        let arguments = expressions(&call.arguments)?;

        let (mnemonic, operands) = match (callee.property.name.as_str(), arguments.as_slice()) {
            // `frame.tries.push({ h: catch, f: finally })`
            ("push", [Expression::ObjectExpression(handlers)])
                if is_frame_property(&callee.object, FRAME_TRIES) =>
            {
                let handlers = [property(handlers, "h")?, property(handlers, "f")?];
                (Mnemonic::Try, self.atoms(handlers)?)
            }

            ("pop", []) if is_frame_property(&callee.object, FRAME_TRIES) => {
                (Mnemonic::EndTry, vec![])
            }

            ("push", [Expression::ObjectExpression(completion)])
                if is_frame_property(&callee.object, FRAME_PENDING) =>
            {
                let value = property(completion, "v")?;
                (Mnemonic::PendingReturn, self.atoms([value])?)
            }

            ("push", [value]) => (Mnemonic::Push, self.atoms([&callee.object, *value])?),

            ("defineProperty", [object, key, Expression::ObjectExpression(descriptor)])
                if is_plain_data_descriptor(descriptor) =>
            {
                let value = property(descriptor, "value")?;
                (
                    Mnemonic::DefineProperty,
                    self.atoms([*object, *key, value])?,
                )
            }

            _ => {
                let (mnemonic, mut operands) = self.call(call)?;
                operands.insert(0, Operand::Discard);
                (mnemonic, operands)
            }
        };
        Some(Operation::new(mnemonic, operands))
    }
}

/// `{ value, writable: true, configurable: true, enumerable: true }`: what a plain assignment would create.
fn is_plain_data_descriptor(descriptor: &ObjectExpression) -> bool {
    // Minified, `true` is `!0`.
    let is_true = |name| matches!(property(descriptor, name), Some(Expression::UnaryExpression(not)) if not.operator == UnaryOperator::LogicalNot);

    descriptor.properties.len() == 4
        && property(descriptor, "value").is_some()
        && ["writable", "configurable", "enumerable"]
            .into_iter()
            .all(is_true)
}
