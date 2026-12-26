use crate::disassemble::function_label;

use crate::decompile::functions::{Function, Functions};

/// How one function's registers are named in the output.
#[derive(Clone, Copy)]
pub struct Scope<'f> {
    pub functions: &'f Functions,
    pub function: &'f Function,
}

impl Scope<'_> {
    /// Whether the register holds a box, shared with inner functions, around its value.
    pub fn is_boxed(&self, register: u32) -> bool {
        register >= self.function.boundary
    }

    /// The variable holding the register itself: the box, when the register is boxed.
    /// Boxed registers carry the function's index, since inner functions reach them by name.
    pub fn variable(&self, register: u32) -> String {
        if self.is_boxed(register) {
            format!("b{register}_{}", self.function.index)
        } else {
            format!("r{register}")
        }
    }

    /// The scope of the function `depth` levels out in the closure tree.
    pub fn ancestor(&self, depth: u32) -> Option<Self> {
        let function = self.functions.ancestor(self.function, depth)?;
        Some(Self { function, ..*self })
    }
}

/// `function () { return fn.apply(this, arguments); }`: a new function object each time it is
/// evaluated, as the dispatcher makes.
pub fn closure(entry: u32) -> String {
    format!(
        "function () {{ return {}.apply(this, arguments); }}",
        function_label(entry)
    )
}
