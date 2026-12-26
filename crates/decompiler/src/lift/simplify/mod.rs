//! Source-to-source passes that reduce a normalized handler to its plainest form.

mod closures;
mod inline;
mod propagate;
mod statements;
mod strings;

use crate::syntax::{Pass, Script};
use oxc::allocator::Allocator;

use crate::lift::names::{self, FRAME};

const PASSES: [Pass; 6] = [
    statements::unpack,
    statements::declare_at_assignment,
    inline::constants,
    propagate::reassigned_locals,
    strings::fold,
    closures::fold,
];

/// Runs the passes until none of them changes the body.
/// A pass whose output no longer parses is discarded.
pub fn simplify(mut body: String) -> String {
    loop {
        let mut changed = false;
        for pass in PASSES {
            if let Some(next) = run(pass, &body).filter(|next| parses(next)) {
                body = next;
                changed = true;
            }
        }

        if !changed {
            return body;
        }
    }
}

/// The body after one pass, or `None` when the pass changes nothing.
fn run(pass: Pass, body: &str) -> Option<String> {
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, body).ok()?;

    let edits = pass(&script);
    if edits.is_empty() {
        return None;
    }

    edits.apply_all(body).ok()
}

fn parses(body: &str) -> bool {
    Script::parse(&Allocator::default(), body).is_ok()
}

/// Whether a name from outside the handler means the same throughout it: an operand or the frame.
fn is_fixed_name(name: &str) -> bool {
    name == FRAME || names::operand_index(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::simplify;

    #[test]
    fn simplifies_string_load_keyed_by_cipher_and_key() {
        let body = r#"var t=__op0__,r=__op1__,i=__op2__,o=__op3__,e=__op4__;REG[i] = -REG[r];var u=STRINGS[e],f=STRINGS[t],c=u+":"+f;CACHE[c]||(CACHE[c]=decrypt(u,f)),REG[o] = CACHE[c]"#;
        assert_eq!(
            simplify(body.to_string()),
            "REG[__op2__] = -REG[__op1__];REG[__op3__] = STR[__op4__][__op0__]"
        );
    }
}
