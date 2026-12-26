//! The primitive operations a handler is split into.
//! The names are ours: the bundle's handlers are fused and carry none.
//!
//! An operation with a result has its destination first. `Call` and `Apply` take the callee, then the receiver, then the arguments.

use std::fmt;

use oxc::syntax::operator::{BinaryOperator, UnaryOperator};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mnemonic {
    Move,
    LoadConstant,
    LoadString,
    TypeOf,
    NewArray,
    NewObject,
    GetGlobal,
    GetProperty,
    SetProperty,
    DeleteProperty,
    /// Defines a writable, configurable, enumerable data property.
    DefineProperty,
    Push,
    /// Collects an object's enumerable keys, as `for...in` visits them.
    Keys,
    Call,
    Apply,
    New,
    Closure,
    Box,
    /// `register, depth, source`: shares the cell in `source` of the frame `depth` levels up.
    Upvalue,
    PostIncrement,
    PostDecrement,
    Unary(UnaryOperator),
    Binary(BinaryOperator),
    Jump,
    /// `test, taken, otherwise`
    Branch,
    Return,
    Throw,
    /// `catch, finally`: opens a protected region.
    Try,
    EndTry,
    /// Takes the caught value off the pending-completion stack.
    Catch,
    /// Records a return to complete once the enclosing finally blocks have run.
    PendingReturn,
    /// Resumes whatever was pending when a finally block began: a throw, a return or a jump.
    EndFinally,
    /// Pops try frames down to the nearest one with a finally block and jumps there.
    Unwind,
    /// JavaScript the splitter has no primitive for, kept as is.
    Expression,
    /// A whole JavaScript function stored in the handler table.
    Native,
}

impl Mnemonic {
    /// `None` for `void` and `delete`, which are not operations on a value.
    pub fn unary(operator: UnaryOperator) -> Option<Self> {
        match operator {
            UnaryOperator::Typeof => Some(Self::TypeOf),
            UnaryOperator::Void | UnaryOperator::Delete => None,
            operator => Some(Self::Unary(operator)),
        }
    }

    /// Whether the first operand is where the result goes rather than something the operation reads.
    pub fn has_destination(self) -> bool {
        matches!(
            self,
            Self::Move
                | Self::LoadConstant
                | Self::LoadString
                | Self::TypeOf
                | Self::NewArray
                | Self::NewObject
                | Self::GetGlobal
                | Self::GetProperty
                | Self::DeleteProperty
                | Self::Keys
                | Self::Call
                | Self::Apply
                | Self::New
                | Self::Closure
                | Self::Box
                | Self::Upvalue
                | Self::PostIncrement
                | Self::PostDecrement
                | Self::Unary(_)
                | Self::Binary(_)
                | Self::Catch
        )
    }

    /// Which operand names a property, or the handler a `Try` installs.
    pub fn key_operand(self) -> Option<usize> {
        match self {
            Self::GetProperty | Self::DeleteProperty => Some(2),
            Self::SetProperty | Self::DefineProperty => Some(1),
            Self::Try => Some(0),
            _ => None,
        }
    }

    pub fn is_constant_load(self) -> bool {
        matches!(self, Self::LoadConstant | Self::LoadString)
    }

    /// Whether the operation changes a register it also reads.
    pub fn is_update(self) -> bool {
        matches!(self, Self::PostIncrement | Self::PostDecrement)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Move => "MOV",
            Self::LoadConstant => "LOADK",
            Self::LoadString => "LOADSTR",
            Self::TypeOf => "TYPEOF",
            Self::NewArray => "NEWARR",
            Self::NewObject => "NEWOBJ",
            Self::GetGlobal => "GETGLOBAL",
            Self::GetProperty => "GETPROP",
            Self::SetProperty => "SETPROP",
            Self::DeleteProperty => "DELPROP",
            Self::DefineProperty => "DEFPROP",
            Self::Push => "PUSH",
            Self::Keys => "KEYS",
            Self::Call => "CALL",
            Self::Apply => "APPLY",
            Self::New => "NEW",
            Self::Closure => "CLOSURE",
            Self::Box => "BOX",
            Self::Upvalue => "UPVALUE",
            Self::PostIncrement => "POSTINC",
            Self::PostDecrement => "POSTDEC",
            Self::Unary(operator) => unary_name(operator),
            Self::Binary(operator) => binary_name(operator),
            Self::Jump => "JMP",
            Self::Branch => "BR",
            Self::Return => "RET",
            Self::Throw => "THROW",
            Self::Try => "TRY",
            Self::EndTry => "ENDTRY",
            Self::Catch => "CATCH",
            Self::PendingReturn => "PENDRET",
            Self::EndFinally => "ENDFINALLY",
            Self::Unwind => "UNWIND",
            Self::Expression => "EXPR",
            Self::Native => "NATIVE",
        }
    }
}

impl fmt::Display for Mnemonic {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.pad(self.name())
    }
}

fn unary_name(operator: UnaryOperator) -> &'static str {
    match operator {
        UnaryOperator::UnaryNegation => "NEG",
        UnaryOperator::UnaryPlus => "TONUM",
        UnaryOperator::LogicalNot => "NOT",
        UnaryOperator::BitwiseNot => "BNOT",
        UnaryOperator::Typeof => "TYPEOF",
        UnaryOperator::Void => "VOID",
        UnaryOperator::Delete => "DELETE",
    }
}

fn binary_name(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::Addition => "ADD",
        BinaryOperator::Subtraction => "SUB",
        BinaryOperator::Multiplication => "MUL",
        BinaryOperator::Division => "DIV",
        BinaryOperator::Remainder => "MOD",
        BinaryOperator::Exponential => "POW",
        BinaryOperator::ShiftLeft => "SHL",
        BinaryOperator::ShiftRight => "SHR",
        BinaryOperator::ShiftRightZeroFill => "USHR",
        BinaryOperator::BitwiseAnd => "AND",
        BinaryOperator::BitwiseOR => "OR",
        BinaryOperator::BitwiseXOR => "XOR",
        BinaryOperator::Equality => "EQ",
        BinaryOperator::Inequality => "NE",
        BinaryOperator::StrictEquality => "SEQ",
        BinaryOperator::StrictInequality => "SNE",
        BinaryOperator::LessThan => "LT",
        BinaryOperator::LessEqualThan => "LE",
        BinaryOperator::GreaterThan => "GT",
        BinaryOperator::GreaterEqualThan => "GE",
        BinaryOperator::In => "IN",
        BinaryOperator::Instanceof => "INSTANCEOF",
    }
}
