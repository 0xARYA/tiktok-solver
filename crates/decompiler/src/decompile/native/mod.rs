//! Functions the bundle keeps as JavaScript: one instruction whose handler is the whole body.

mod locals;
mod rewriter;

use std::collections::BTreeSet;

use crate::lift::registers;
use crate::syntax::{Edits, Script};
use oxc::allocator::Allocator;
use oxc::ast_visit::Visit;

use crate::decompile::scope::Scope;

use rewriter::Rewriter;

pub use locals::free_names;

/// The registers every native body gets as variables.
const PRELOADED: [u32; 3] = [registers::RETURN, registers::THIS, registers::ARGUMENTS];

/// A native handler's body rewritten to stand alone as a function body.
pub struct Native {
    pub body: String,
    /// The variables of this function's registers the body names.
    used: BTreeSet<String>,
    /// The variables of the boxed registers the body creates in a loop.
    boxes: Vec<String>,
}

impl Native {
    /// Declarators for the preloaded registers, the plain ones the body names, then its boxes.
    pub fn declarations(&self) -> Vec<String> {
        let mut declarations = Vec::new();
        for register in PRELOADED {
            declarations.push(match registers::preloaded(register) {
                Some(value) => format!("r{register} = {value}"),
                None => format!("r{register}"),
            });
        }

        let preloaded = PRELOADED.map(|register| format!("r{register}"));
        let is_plain = |name: &&String| !self.boxes.contains(name) && !preloaded.contains(name);
        declarations.extend(self.used.iter().filter(is_plain).cloned());

        let boxes = self.boxes.iter();
        declarations.extend(boxes.map(|name| format!("{name} = {{ v: void 0 }}")));
        declarations
    }
}

/// Rewrites a native handler: registers become variables, re-entries become calls of the
/// functions they enter, and `return` hands back the return register as the dispatcher would.
///
/// `captured` holds the names inner functions expect to find outside this one. A local of the same
/// name would capture them once those functions are nested here, so such locals are renamed.
pub fn rewrite(source: &str, scope: Scope, captured: &BTreeSet<String>) -> Result<Native, String> {
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, source).map_err(|error| error.to_string())?;

    let mut rewriter = Rewriter {
        script: &script,
        scope,
        edits: Edits::default(),
        used: BTreeSet::new(),
        boxes: Vec::new(),
        function_depth: 0,
        loop_depth: 0,
        failure: None,
    };
    rewriter.visit_program(script.program);
    rewriter.rename_locals(captured);
    if let Some(failure) = rewriter.failure {
        return Err(failure);
    }

    let body = rewriter.edits.apply_all(source);
    Ok(Native {
        body: body.map_err(|error| error.to_string())?,
        used: rewriter.used,
        boxes: rewriter.boxes,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{free_names, rewrite};
    use crate::decompile::functions::Functions;
    use crate::decompile::scope::Scope;

    #[test]
    fn renames_a_local_an_inner_function_expects_from_outside() {
        let functions = Functions::single(0, 9);
        let scope = Scope {
            functions: &functions,
            function: functions.get(0),
        };
        let captured = BTreeSet::from(["e".to_string()]);

        let native = rewrite(
            "for (var e = frame.regs[6][0], u = 0; u < e; u++) e.x = u;",
            scope,
            &captured,
        )
        .unwrap();

        assert_eq!(
            native.body,
            "for (var e$0 = r6[0], u = 0; u < e$0; u++) e$0.x = u;"
        );
    }

    #[test]
    fn lists_names_used_but_not_declared() {
        let names =
            free_names("b && (e = e.slice(17), b = 0); var t = frame.regs[6][0]; return t;");
        assert_eq!(names, BTreeSet::from(["b", "e", "frame"].map(String::from)));
    }
}
