//! Operations to statements, for the instructions the structured output can express.

mod arguments;

use crate::disassemble::{Instruction, Value};
use crate::lift::names::{FRAME, OPERAND_PREFIX, REGISTERS};
use crate::lift::registers::RETURN;
use crate::lift::{Mnemonic, Operand, Operation};

use crate::decompile::ir::{Expr, Stmt, Terminator};
use crate::decompile::runtime::{DEFINE, KEYS, LOOKUP};

pub use arguments::Arguments;

/// One instruction as statements, and how it leaves when it does not just run on.
pub struct Translated {
    pub address: u32,
    /// Where the next instruction in memory starts.
    pub end: u32,
    pub statements: Vec<Stmt>,
    pub terminator: Option<Terminator>,
    /// Set when the instruction ends by opening a protected region.
    pub try_region: Option<TryRegion>,
    /// Set when the instruction ends a finalizer: how many of its statements come before that point.
    pub end_finally: Option<usize>,
}

pub struct TryRegion {
    /// The register holding the handler's address.
    pub handler: u32,
    /// Whether the region has a `finally` block, as the bytecode states it.
    pub finally: Expr,
}

/// Fails, saying why, for an instruction the output cannot express: code kept as written that
/// uses the virtual machine, or control transfer in the middle of the instruction.
pub fn instruction(arguments: &Arguments, instruction: &Instruction) -> Result<Translated, String> {
    let operations = instruction.operations(arguments.machine);
    let mut translated = Translated {
        address: instruction.address,
        end: instruction.end(),
        statements: Vec::new(),
        terminator: None,
        try_region: None,
        end_finally: None,
    };

    for operation in operations {
        let mnemonic = operation.mnemonic;
        if translated.terminator.is_some() || translated.try_region.is_some() {
            return Err(format!(
                "{mnemonic} follows a control transfer in the same instruction"
            ));
        }

        let translator = Translator {
            arguments,
            instruction,
            operation,
        };
        translated
            .add(&translator)
            .ok_or_else(|| format!("{mnemonic} has a form the decompiler does not handle"))?;
    }

    let has_return = operations
        .iter()
        .any(|operation| operation.mnemonic == Mnemonic::Return);
    if has_return || instruction.returns(arguments.machine) {
        if translated.terminator.is_some() {
            return Err("a return follows a control transfer in the same instruction".into());
        }
        translated.terminator = Some(Terminator::Return(Expr::Register(RETURN)));
    }

    Ok(translated)
}

impl Translated {
    /// Returns `None` for an operation the output cannot express.
    fn add(&mut self, translator: &Translator) -> Option<()> {
        match translator.operation.mnemonic {
            Mnemonic::Try => self.try_region = Some(translator.try_region()?),
            Mnemonic::EndFinally if self.end_finally.is_some() => return None,
            Mnemonic::EndFinally => self.end_finally = Some(self.statements.len()),
            _ => match translator.terminator() {
                Some(terminator) => self.terminator = Some(terminator),
                None => self.statements.push(translator.statement()?),
            },
        }
        Some(())
    }
}

struct Translator<'a> {
    arguments: &'a Arguments<'a>,
    instruction: &'a Instruction,
    operation: &'a Operation,
}

impl Translator<'_> {
    fn value(&self, index: usize) -> Option<Value> {
        let operand = self.operation.operands.get(index)?;
        self.instruction.resolve(self.arguments.machine, operand)
    }

    fn argument(&self, index: usize) -> Option<Expr> {
        self.arguments.expression(self.value(index)?)
    }

    fn boxed(&self, index: usize) -> Option<Box<Expr>> {
        self.argument(index).map(Box::new)
    }

    fn arguments_from(&self, start: usize) -> Option<Vec<Expr>> {
        (start..self.operation.operands.len())
            .map(|index| self.argument(index))
            .collect()
    }

    /// The operand as a code address.
    fn address(&self, index: usize) -> Option<u32> {
        self.value(index)?.address()
    }

    /// The variable holding the register named by the first operand, box and all.
    fn destination_variable(&self) -> Option<Expr> {
        let Value::Register(register) = self.value(0)? else {
            return None;
        };
        Some(Expr::Opaque(self.arguments.variable(register)))
    }

    /// The variable an enclosing function keeps the shared register in.
    fn upvalue(&self) -> Option<Expr> {
        let (Value::Integer(depth), Value::Register(register)) = (self.value(1)?, self.value(2)?)
        else {
            return None;
        };
        let owner = self.arguments.scope.ancestor(depth)?;
        Some(Expr::Opaque(owner.variable(register)))
    }

    /// Code `lift` kept as written, when it touches nothing of the virtual machine.
    fn verbatim(&self) -> Option<Stmt> {
        let Value::Source(source) = self.value(0)? else {
            return None;
        };

        let register_access = format!("{REGISTERS}[");
        let machine_names = [register_access.as_str(), OPERAND_PREFIX, FRAME];
        let touches_machine = machine_names.iter().any(|name| source.contains(name));
        (!touches_machine).then_some(Stmt::Verbatim(source))
    }

    /// `TRY handler, finally`
    fn try_region(&self) -> Option<TryRegion> {
        let Expr::Register(handler) = self.argument(0)? else {
            return None;
        };
        let finally = self.argument(1)?;
        Some(TryRegion { handler, finally })
    }

    fn terminator(&self) -> Option<Terminator> {
        match self.operation.mnemonic {
            Mnemonic::Jump => Some(Terminator::Jump(self.address(0)?)),
            Mnemonic::Branch => Some(Terminator::Branch {
                condition: self.argument(0)?,
                taken: self.address(1)?,
                otherwise: self.address(2)?,
            }),
            Mnemonic::Throw => Some(Terminator::Throw(self.argument(0)?)),
            // Leaving through the finalizers with a pending return: `PENDRET` put the value in the return register.
            Mnemonic::Unwind => Some(Terminator::Return(Expr::Register(RETURN))),
            _ => None,
        }
    }

    fn statement(&self) -> Option<Stmt> {
        Some(match self.operation.mnemonic {
            Mnemonic::EndTry => Stmt::LeaveTry,
            Mnemonic::Expression => self.verbatim()?,
            Mnemonic::Catch => self.store(Expr::Caught)?,
            Mnemonic::SetProperty => Stmt::Store {
                target: Expr::Member(self.boxed(0)?, self.boxed(1)?),
                value: self.argument(2)?,
            },
            Mnemonic::DefineProperty => {
                Stmt::Evaluate(Expr::Helper(DEFINE, self.arguments_from(0)?))
            }
            Mnemonic::Push => Stmt::Evaluate(Expr::Append(self.boxed(0)?, self.boxed(1)?)),
            Mnemonic::Return | Mnemonic::PendingReturn => Stmt::Assign {
                register: RETURN,
                value: self.argument(0)?,
            },
            Mnemonic::Box => Stmt::Store {
                target: self.destination_variable()?,
                value: Expr::NewBox(self.boxed(1)?),
            },
            Mnemonic::Upvalue => Stmt::Store {
                target: self.destination_variable()?,
                value: self.upvalue()?,
            },
            _ => self.store(self.computed()?)?,
        })
    }

    /// Puts a computed value in the operation's destination.
    fn store(&self, value: Expr) -> Option<Stmt> {
        if self.operation.operands.first() == Some(&Operand::Discard) {
            return Some(Stmt::Evaluate(value));
        }

        Some(match self.argument(0)? {
            Expr::Register(register) => Stmt::Assign { register, value },
            target => Stmt::Store { target, value },
        })
    }

    /// The value an operation computes, for those that compute one.
    fn computed(&self) -> Option<Expr> {
        Some(match self.operation.mnemonic {
            Mnemonic::Move | Mnemonic::LoadConstant | Mnemonic::LoadString => self.argument(1)?,
            Mnemonic::NewArray => Expr::Array(Vec::new()),
            Mnemonic::NewObject => Expr::Object(Vec::new()),
            Mnemonic::GetGlobal => match self.value(1)? {
                Value::String(name) => Expr::Global(name),
                _ => Expr::Helper(LOOKUP, vec![self.argument(1)?]),
            },
            Mnemonic::GetProperty => Expr::Member(self.boxed(1)?, self.boxed(2)?),
            Mnemonic::DeleteProperty => Expr::Unary(
                "delete ",
                Box::new(Expr::Member(self.boxed(1)?, self.boxed(2)?)),
            ),
            Mnemonic::Keys => Expr::Helper(KEYS, vec![self.argument(1)?]),
            Mnemonic::Call => Expr::Call {
                callee: self.boxed(1)?,
                receiver: self.boxed(2)?,
                arguments: self.arguments_from(3)?,
            },
            Mnemonic::Apply => Expr::Apply {
                callee: self.boxed(1)?,
                receiver: self.boxed(2)?,
                list: self.boxed(3)?,
            },
            Mnemonic::New => Expr::New {
                constructor: self.boxed(1)?,
                arguments: self.arguments_from(2)?,
            },
            Mnemonic::Closure => Expr::Closure(self.address(1)?),
            Mnemonic::TypeOf => Expr::Unary("typeof ", self.boxed(1)?),
            Mnemonic::PostIncrement => Expr::PostUpdate("++", self.boxed(1)?),
            Mnemonic::PostDecrement => Expr::PostUpdate("--", self.boxed(1)?),
            Mnemonic::Unary(operator) => Expr::Unary(operator.as_str(), self.boxed(1)?),
            Mnemonic::Binary(operator) => {
                Expr::Binary(operator.as_str(), self.boxed(1)?, self.boxed(2)?)
            }
            _ => return None,
        })
    }
}
