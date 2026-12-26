use crate::decompile::graph::cfg::Block;
use crate::decompile::ir::Expr;

/// Writes `r[key].call(r, ...)` as the method call `r[key](...)`, which reads `r` once.
/// Returns whether any call in the block changed.
pub(super) fn as_method_calls(block: &mut Block) -> bool {
    let mut changed = false;
    for item in 0..=block.statements.len() {
        for expression in block.expressions_mut(item) {
            changed |= rewrite(expression);
        }
    }
    changed
}

fn rewrite(expression: &mut Expr) -> bool {
    let mut changed = false;
    for child in expression.children_mut() {
        changed |= rewrite(child);
    }

    if let Expr::Call {
        callee,
        receiver,
        arguments,
    } = expression
        && let Expr::Member(object, key) = callee.as_mut()
        && matches!(**object, Expr::Register(_))
        && object == receiver
    {
        *expression = Expr::Method {
            object: std::mem::replace(object, Box::new(Expr::undefined())),
            key: std::mem::replace(key, Box::new(Expr::undefined())),
            arguments: std::mem::take(arguments),
        };
        changed = true;
    }
    changed
}
