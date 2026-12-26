use std::collections::HashMap;

use crate::syntax::{Edits, Script, binding_symbol};
use oxc::ast::ast::*;
use oxc::semantic::SymbolId;
use oxc::span::{GetSpan, Span};

use super::inline::is_free_of_effects;
use crate::lift::names::REGISTERS;
use crate::lift::patterns::comma_parts;

/// Gives work packed into another statement a statement of its own.
pub fn unpack(script: &Script) -> Edits {
    let mut edits = Edits::default();
    let mut follows_loop = false;

    for statement in &script.program.body {
        match statement {
            Statement::IfStatement(branch) => {
                move_out(script, statement, &branch.test, &mut edits);
                name_before_guard(script, statement, &branch.test, &mut edits);
            }
            Statement::ForInStatement(each) => move_out(script, statement, &each.right, &mut edits),
            Statement::ThrowStatement(throw) => {
                move_out(script, statement, &throw.argument, &mut edits)
            }
            Statement::ExpressionStatement(only) => {
                remove_idle(only, &mut edits);
                if follows_loop {
                    split_first(script, only, &mut edits);
                }
            }
            _ => {}
        }

        follows_loop = matches!(statement, Statement::ForInStatement(_));
    }

    edits
}

/// `if (a, b, test)` becomes `a; b; if (test)`, without the parts that do nothing.
fn move_out(script: &Script, statement: &Statement, packed: &Expression, edits: &mut Edits) {
    let [parts @ .., last] = comma_parts(packed) else {
        return;
    };
    if parts.is_empty() {
        return;
    }

    let moved: String = parts
        .iter()
        .filter(|part| !is_free_of_effects(part))
        .map(|part| format!("{};", script.text(part.span())))
        .collect();
    let start = statement.span().start;
    let opening = script.text(Span::new(start, packed.span().start));
    edits.replace(
        Span::new(start, last.span().start),
        format!("{moved}{opening}"),
    );
}

/// `if (!((name = value) in object))` becomes `name = value; if (!(name in object))`.
fn name_before_guard(script: &Script, statement: &Statement, test: &Expression, edits: &mut Edits) {
    let Expression::UnaryExpression(negation) = test else {
        return;
    };
    let Expression::BinaryExpression(membership) = &negation.argument else {
        return;
    };
    let Expression::AssignmentExpression(naming) = &membership.left else {
        return;
    };

    let start = Span::empty(statement.span().start);
    edits.replace(start, format!("{};", script.text(naming.span)));
    edits.replace(naming.span, script.text(naming.left.span()));
}

/// Drops the parts of an expression statement that do nothing.
fn remove_idle(statement: &ExpressionStatement, edits: &mut Edits) {
    let parts = comma_parts(&statement.expression);
    let spans: Vec<Span> = parts.iter().map(GetSpan::span).collect();
    let idle: Vec<bool> = parts.iter().map(is_free_of_effects).collect();
    if !edits.remove_items(&spans, &idle) {
        edits.delete(statement.span);
    }
}

/// `a, b, c;` becomes `a; b, c;`, so that what finishes a loop stands on its own.
fn split_first(script: &Script, statement: &ExpressionStatement, edits: &mut Edits) {
    if let [first, second, ..] = comma_parts(&statement.expression)
        && !is_free_of_effects(first)
        && !is_free_of_effects(second)
        && script.text(first.span()).starts_with(REGISTERS)
    {
        edits.replace(Span::new(first.span().end, second.span().start), ";");
    }
}

/// `var a, b; a = value;` becomes `var b; var a = value;`.
pub fn declare_at_assignment(script: &Script) -> Edits {
    let assignments: HashMap<SymbolId, Span> = script
        .program
        .body
        .iter()
        .filter_map(|statement| sole_assignment(script, statement))
        .collect();

    let mut edits = Edits::default();
    for statement in &script.program.body {
        let Statement::VariableDeclaration(declaration) = statement else {
            continue;
        };

        let mut moved = Vec::new();
        for declarator in &declaration.declarations {
            let assignment =
                binding_symbol(&declarator.id).and_then(|local| assignments.get(&local));
            if let Some(assignment) = assignment {
                edits.replace(Span::empty(assignment.start), "var ");
            }

            moved.push(assignment.is_some());
        }

        if moved.contains(&true) {
            edits.remove_declarators(declaration, &moved);
        }
    }

    edits
}

/// The local a top-level statement assigns, and the assignment, when that is its only one.
fn sole_assignment(script: &Script, statement: &Statement) -> Option<(SymbolId, Span)> {
    let Statement::ExpressionStatement(statement) = statement else {
        return None;
    };
    let Expression::AssignmentExpression(assignment) = &statement.expression else {
        return None;
    };
    let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left else {
        return None;
    };

    let local = script.symbol(target)?;
    let is_sole =
        assignment.operator == AssignmentOperator::Assign && script.is_assigned_once(local);
    is_sole.then_some((local, assignment.span))
}

#[cfg(test)]
mod tests {
    use super::{declare_at_assignment, unpack};
    use crate::lift::simplify::run;

    #[test]
    fn moves_packed_work_in_front() {
        assert_eq!(
            run(unpack, "if(__op0__,REG[__op1__]={},!(a in b))throw c").as_deref(),
            Some("REG[__op1__]={};if(!(a in b))throw c")
        );
        assert_eq!(
            run(unpack, "for(var k in __op0__,C=[],REG[__op1__])C.push(k)").as_deref(),
            Some("C=[];for(var k in REG[__op1__])C.push(k)")
        );
        assert_eq!(
            run(unpack, "if(!((B=STR[1][2])in GLOBAL))throw B").as_deref(),
            Some("B=STR[1][2];if(!((B)in GLOBAL))throw B")
        );
    }

    #[test]
    fn declares_a_local_where_it_is_assigned() {
        assert_eq!(
            run(declare_at_assignment, "var a,b;a=[];f(a,b)").as_deref(),
            Some("var b;var a=[];f(a,b)")
        );
        assert_eq!(run(declare_at_assignment, "var a;a=1;a=2;f(a)"), None);
    }
}
