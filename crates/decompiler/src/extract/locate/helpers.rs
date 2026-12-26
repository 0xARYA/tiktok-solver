//! The small functions beside the dispatcher that handlers do their work with.

use oxc::ast::ast::Function;

use super::dispatcher::Dispatcher;
use super::role::Role;
use crate::extract::image::{ByteOrder, Width};
use crate::syntax::{Script, binding_name};

/// The role of a helper, told by its normalized body.
pub fn classify(script: &Script, function: &Function, dispatcher: &Dispatcher) -> Option<Role> {
    let body = normalized_body(script, function, dispatcher)?;
    let little = dispatcher.byte_order == ByteOrder::Little;

    let role = match body.as_str() {
        "return BC[p0.ip++]" => Role::Operand(Width::U8),
        "return BC[p0.ip++]|BC[p0.ip++]<<8" if little => Role::Operand(Width::U16),
        "return BC[p0.ip++]<<8|BC[p0.ip++]" if !little => Role::Operand(Width::U16),
        "return BC[p0.ip++]|BC[p0.ip++]<<8|BC[p0.ip++]<<16" if little => Role::Operand(Width::U24),
        "return BC[p0.ip++]<<16|BC[p0.ip++]<<8|BC[p0.ip++]" if !little => Role::Operand(Width::U24),
        "return p1>=p0.boundary?p0.regs[p1].v:p0.regs[p1]" => Role::Read,
        "p1>=p0.boundary?p0.regs[p1].v=p2:p0.regs[p1]=p2" => Role::Write,
        "return p0.regs[p1]" => Role::RawRead,
        "p0.regs[p1]=p2" => Role::RawWrite,
        "return p1>=p0.boundary?p0.regs[p1].v++:p0.regs[p1]++" => Role::PostIncrement,
        "return p1>=p0.boundary?p0.regs[p1].v--:p0.regs[p1]--" => Role::PostDecrement,
        "return{v:p0}" => Role::Cell,
        _ if pops_to_catch(&body) => Role::Unwind,
        _ => return None,
    };
    Some(role)
}

/// The body without whitespace, its parameters written `p0`, `p1`..., the bytecode `BC`,
/// and the properties of the frame by their stable names.
fn normalized_body(
    script: &Script,
    function: &Function,
    dispatcher: &Dispatcher,
) -> Option<String> {
    let parameters: Vec<&str> = function
        .params
        .items
        .iter()
        .filter_map(|parameter| binding_name(&parameter.pattern))
        .collect();
    let rename = |word: &str, is_property: bool| {
        if is_property {
            let stable_name = dispatcher.fields.stable_name(word);
            return stable_name.unwrap_or(word).to_string();
        }

        match parameters.iter().position(|parameter| *parameter == word) {
            Some(index) => format!("p{index}"),
            None if word == dispatcher.bytecode_name => "BC".to_string(),
            None => word.to_string(),
        }
    };

    let body = script.text(function.body.as_ref()?.span);
    let statements = body.strip_prefix('{')?.strip_suffix('}')?;
    let normalized = rewrite_words(statements, rename);
    Some(normalized.trim_end_matches(';').to_string())
}

/// Passes every word but the keys of objects through `rename`, which also hears whether the word follows a dot.
fn rewrite_words(text: &str, rename: impl Fn(&str, bool) -> String) -> String {
    let is_word =
        |character: char| character.is_ascii_alphanumeric() || character == '_' || character == '$';
    let mut output = String::new();
    let mut rest = text;

    while let Some(first) = rest.chars().next() {
        if is_word(first) {
            let end = rest
                .find(|character| !is_word(character))
                .unwrap_or(rest.len());
            if output.ends_with(is_word) {
                output.push(' ');
            }

            let (word, after) = rest.split_at(end);
            let is_key = output.ends_with(['{', ',']) && after.trim_start().starts_with(':');
            if is_key {
                output.push_str(word);
            } else {
                output.push_str(&rename(word, output.ends_with('.')));
            }
            rest = after;
        } else {
            if !first.is_whitespace() {
                output.push(first);
            }
            rest = &rest[first.len_utf8()..];
        }
    }

    output
}

fn pops_to_catch(body: &str) -> bool {
    body.contains("p0.tries.pop()") && body.contains("p0.ip=p0.tries[p0.tries.length-1].")
}

#[cfg(test)]
mod tests {
    use super::rewrite_words;

    /// A build may give its bytecode the name of a key.
    #[test]
    fn keeps_the_keys_of_objects() {
        let rename = |word: &str, _| if word == "v" { "BC" } else { word }.to_string();
        assert_eq!(rewrite_words("return { v: v }", rename), "return{v:BC}");
    }
}
