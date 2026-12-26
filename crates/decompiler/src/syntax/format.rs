use oxc::allocator::Allocator;
use oxc::codegen::{Codegen, CodegenOptions, IndentChar};

use crate::error::Result;
use crate::syntax::script::Script;

/// Parses JavaScript and prints it again with oxc's code generator.
pub fn format(source: &str) -> Result<String> {
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, source)?;

    let options = CodegenOptions {
        indent_char: IndentChar::Space,
        indent_width: 2,
        ..CodegenOptions::default()
    };
    let printed = Codegen::new()
        .with_options(options)
        .with_source_text(source)
        .build(script.program);

    Ok(printed.code)
}
