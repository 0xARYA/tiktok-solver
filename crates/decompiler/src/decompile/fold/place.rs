use crate::decompile::ir::Expr;

/// The position of the key among a method call's children: object, key, arguments.
const METHOD_KEY: usize = 1;

/// Puts `value` where `register` is read, when that read is the first thing with an effect
/// the expressions evaluate. Returns whether it was placed.
pub fn place_first(expressions: Vec<&mut Expr>, register: u32, value: &Expr) -> bool {
    let mut effect_seen = false;
    expressions
        .into_iter()
        .any(|expression| place(expression, register, value, &mut effect_seen) == Placement::Placed)
}

#[derive(PartialEq)]
enum Placement {
    Placed,
    /// The read exists, but something with an effect is evaluated before it, or it is an update.
    Blocked,
    Absent,
}

/// Puts `value` where `register` is read, walking in evaluation order.
///
/// Anything evaluated before the read may matter to the value, or the value to it. A read of
/// one of the program's own variables is the exception when the value calls nothing: only the
/// program's own code assigns its variables, and reading a property is taken not to run any.
fn place(expression: &mut Expr, register: u32, value: &Expr, effect_seen: &mut bool) -> Placement {
    if *expression == Expr::Register(register) {
        if *effect_seen {
            return Placement::Blocked;
        }
        *expression = value.clone();
        return Placement::Placed;
    }

    // `r++` changes the register it names, so no other can stand in for it.
    if matches!(expression, Expr::PostUpdate(_, updated) if **updated == Expr::Register(register)) {
        return Placement::Blocked;
    }

    // A method call looks its method up after the object and the key, before any argument.
    let lookup_after = matches!(expression, Expr::Method { .. }).then_some(METHOD_KEY);
    for (position, child) in expression.children_mut().into_iter().enumerate() {
        let placement = place(child, register, value, effect_seen);
        if placement != Placement::Absent {
            return placement;
        }
        *effect_seen |= lookup_after == Some(position);
    }

    let is_stable = match expression {
        // A global object such as `Math` or `window` is taken to stay what it is.
        Expr::Register(_) | Expr::Literal(_) | Expr::Global(_) => true,
        Expr::Opaque(_) | Expr::Caught => !calls_anything(value),
        _ => false,
    };
    *effect_seen |= !is_stable;
    Placement::Absent
}

/// Whether evaluating the expression can run a function of the program.
fn calls_anything(expression: &Expr) -> bool {
    expression.subtree().any(|part| {
        matches!(
            part,
            Expr::Call { .. }
                | Expr::Apply { .. }
                | Expr::New { .. }
                | Expr::Method { .. }
                | Expr::Helper(..)
                | Expr::Append(..)
                | Expr::PostUpdate(..)
        )
    })
}
