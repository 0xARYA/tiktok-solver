use crate::extract::Role;
use crate::syntax::{Edits, Script, is_named};
use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};
use oxc::span::GetSpan;
use oxc::syntax::scope::ScopeFlags;

use crate::lift::names::{CLOSURE, FRAME};

/// Folds `function () { return enter(ip, frame, this, arguments, 0, boundary) }` into `closure(ip, boundary)`.
pub fn fold(script: &Script) -> Edits {
    let mut folder = Folder {
        script,
        edits: Edits::default(),
    };
    folder.visit_program(script.program);
    folder.edits
}

struct Folder<'s, 'a> {
    script: &'s Script<'a>,
    edits: Edits,
}

impl Folder<'_, '_> {
    /// `closure(ip, boundary)`, when all the function does is re-enter the dispatcher.
    fn closure(&self, function: &Function) -> Option<String> {
        let (ip, boundary) = reentry(function)?;
        let ip = self.script.text(ip.span());
        let boundary = self.script.text(boundary.span());
        Some(format!("{CLOSURE}({ip}, {boundary})"))
    }
}

impl<'a> Visit<'a> for Folder<'_, 'a> {
    fn visit_function(&mut self, function: &Function<'a>, flags: ScopeFlags) {
        match self.closure(function) {
            Some(closure) => self.edits.replace(function.span, closure),
            None => walk::walk_function(self, function, flags),
        }
    }

    /// As the constructor in `new function () {...}(...)`, the call needs parentheses to stay the constructor.
    fn visit_new_expression(&mut self, new: &NewExpression<'a>) {
        let closure = match &new.callee {
            Expression::FunctionExpression(constructor) => self.closure(constructor),
            _ => None,
        };
        match closure {
            Some(closure) => self
                .edits
                .replace(new.callee.span(), format!("({closure})")),
            None => self.visit_expression(&new.callee),
        }

        for argument in &new.arguments {
            self.visit_argument(argument);
        }
    }
}

/// The entry point and boundary of an anonymous function that only re-enters the dispatcher.
fn reentry<'e, 'a>(function: &'e Function<'a>) -> Option<(&'e Argument<'a>, &'e Argument<'a>)> {
    let [Statement::ReturnStatement(statement)] = function.body.as_ref()?.statements.as_slice()
    else {
        return None;
    };
    let Some(Expression::CallExpression(call)) = &statement.argument else {
        return None;
    };
    let [
        ip,
        Argument::Identifier(state),
        Argument::ThisExpression(_),
        Argument::Identifier(arguments),
        _,
        boundary,
    ] = call.arguments.as_slice()
    else {
        return None;
    };

    let is_plain =
        function.is_expression() && function.id.is_none() && function.params.items.is_empty();
    let is_forwarding = is_named(&call.callee, Role::Enter.name())
        && state.name == FRAME
        && arguments.name == "arguments";
    (is_plain && is_forwarding).then_some((ip, boundary))
}

#[cfg(test)]
mod tests {
    use super::fold;
    use crate::lift::simplify::run;

    #[test]
    fn keeps_a_folded_constructor_the_constructor() {
        let body = "REG[__op0__] = new function(){return enter(7,frame,this,arguments,0,9)}(1)";
        assert_eq!(
            run(fold, body).as_deref(),
            Some("REG[__op0__] = new (closure(7, 9))(1)")
        );
    }

    #[test]
    fn keeps_functions_that_do_more() {
        assert_eq!(
            run(
                fold,
                "REG[__op0__] = function(n){return enter(1,frame,this,arguments,0,2)}"
            ),
            None
        );
    }
}
