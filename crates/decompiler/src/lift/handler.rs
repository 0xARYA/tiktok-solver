use crate::error::Result;
use crate::extract::HandlerSource;
use crate::syntax::Script;
use oxc::allocator::Allocator;
use oxc::codegen::Codegen;

use crate::lift::flow;
use crate::lift::machine::{Flow, Handler, Operation};
use crate::lift::mnemonic::Mnemonic;
use crate::lift::operand::Operand;
use crate::lift::operations;

/// Lifts one handler, given its simplified body, to operations.
/// A handler that cannot be lifted stays as native source.
pub fn lift(source: &HandlerSource, body: &str) -> Handler {
    try_lift(source, body).unwrap_or_else(|error| Handler {
        operands: source.operands.clone(),
        operations: vec![native(&source.body)],
        flow: Flow::default(),
        closures: Vec::new(),
        problem: source.problem.clone().or(Some(error.to_string())),
    })
}

fn try_lift(source: &HandlerSource, body: &str) -> Result<Handler> {
    // Operations quote the source they are read from, so it is laid out first.
    let formatted = format(body)?;
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, &formatted)?;

    let has_operands = !source.operands.is_empty();
    let (mut flow, closures) = flow::analyze(&script, has_operands);
    let mut operations = operations::split(&script);

    let has_operation = |mnemonic| {
        operations
            .iter()
            .any(|operation| operation.mnemonic == mnemonic)
    };
    flow.falls_through &= !has_operation(Mnemonic::Return);

    let is_plain_javascript = !has_operands && has_operation(Mnemonic::Expression);
    if is_plain_javascript {
        operations = vec![native(formatted.trim_end())];
    }

    Ok(Handler {
        operands: source.operands.clone(),
        operations,
        flow,
        closures,
        problem: source.problem.clone(),
    })
}

fn format(body: &str) -> Result<String> {
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, body)?;
    Ok(Codegen::new().build(script.program).code)
}

fn native(source: &str) -> Operation {
    Operation::new(Mnemonic::Native, vec![Operand::Source(source.to_string())])
}

#[cfg(test)]
mod tests {
    use crate::extract::{HandlerSource, Width};

    use super::lift;

    #[test]
    fn a_handler_that_returns_an_operand_does_not_fall_through() {
        let source = HandlerSource {
            operands: vec![Width::U16],
            body: String::new(),
            problem: None,
        };
        let falls_through = |body| lift(&source, body).flow.falls_through;

        assert!(falls_through("REG[5] = REG[__op0__];"));
        assert!(!falls_through("frame.regs[4] = REG[__op0__];"));
    }
}
