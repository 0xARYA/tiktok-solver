mod apply;
mod trace;

use crate::syntax::{Edits, Script};
use oxc::ast_visit::Visit;

use apply::Apply;
use trace::Trace;

/// Replaces locals that are reassigned in straight-line code, each time to a constant,
/// with the constant in force at every read. The minifier reuses one local for several
/// pool lookups; this undoes that.
pub fn reassigned_locals(script: &Script) -> Edits {
    let mut trace = Trace::new(script);
    trace.visit_program(script.program);

    let mut apply = Apply {
        trace: &trace,
        edits: Edits::default(),
    };
    apply.visit_program(script.program);

    let mut edits = apply.edits;
    for (span, constant) in trace.followed_reads() {
        if !edits.covers(span) {
            edits.replace(span, constant);
        }
    }

    edits
}

#[cfg(test)]
mod tests {
    use super::reassigned_locals;
    use crate::lift::simplify::run;

    #[test]
    fn replaces_a_reused_local_with_each_constant_in_turn() {
        let body = r#"var t,c=STRINGS[__op0__];CACHE[t=c+":"+c]||(CACHE[t]=decrypt(c,c)),REG[__op5__]=CACHE[t],c=STRINGS[__op1__],REG[__op2__]=c"#;
        let expected = r#"CACHE[((STRINGS[__op0__]+":")+STRINGS[__op0__])]||(CACHE[((STRINGS[__op0__]+":")+STRINGS[__op0__])]=decrypt(STRINGS[__op0__],STRINGS[__op0__])),REG[__op5__]=CACHE[((STRINGS[__op0__]+":")+STRINGS[__op0__])],REG[__op2__]=STRINGS[__op1__]"#;
        assert_eq!(run(reassigned_locals, body).as_deref(), Some(expected));
    }

    #[test]
    fn follows_a_local_into_an_incremented_register() {
        assert_eq!(
            run(reassigned_locals, "var q;q=__op0__,REG[__op1__]=REG[q]++").as_deref(),
            Some("REG[__op1__]=REG[__op0__]++")
        );
    }

    #[test]
    fn leaves_a_local_assigned_in_a_loop() {
        assert_eq!(
            run(
                reassigned_locals,
                "var w=frame,i=0;for(;i<__op0__;i++)w=w.parent;REG[__op1__]=w"
            ),
            None
        );
    }
}
