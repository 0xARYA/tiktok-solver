use oxc::allocator::Allocator;
use oxc::ast::AstKind;
use oxc::ast::ast::{BindingPattern, Expression, IdentifierReference, Program};
use oxc::parser::{ParseOptions, Parser};
use oxc::semantic::{Semantic, SemanticBuilder, SymbolId};
use oxc::span::{SourceType, Span};

use crate::error::{Error, Result};

/// A parsed script together with its scope and symbol tables.
pub struct Script<'a> {
    pub source: &'a str,
    pub program: &'a Program<'a>,
    pub semantic: Semantic<'a>,
}

impl<'a> Script<'a> {
    pub fn parse(allocator: &'a Allocator, source: &'a str) -> Result<Self> {
        let options = ParseOptions {
            preserve_parens: false,
            allow_return_outside_function: true,
            ..ParseOptions::default()
        };
        let parsed = Parser::new(allocator, source, SourceType::script())
            .with_options(options)
            .parse();

        if parsed.fatal_error || !parsed.diagnostics.is_empty() {
            let first = parsed.diagnostics.first().map(ToString::to_string);
            return Err(Error::Parse(first.unwrap_or_default()));
        }

        let program = &*allocator.alloc(parsed.program);
        let semantic = SemanticBuilder::new()
            .with_build_nodes(true)
            .build(program)
            .semantic;

        Ok(Self {
            source,
            program,
            semantic,
        })
    }

    pub fn text(&self, span: Span) -> &'a str {
        span.source_text(self.source)
    }

    pub fn symbol(&self, identifier: &IdentifierReference) -> Option<SymbolId> {
        let reference = identifier.reference_id.get()?;
        self.semantic.scoping().get_reference(reference).symbol_id()
    }

    pub fn is_reassigned(&self, symbol: SymbolId) -> bool {
        self.semantic.scoping().symbol_is_mutated(symbol)
    }

    /// Whether one assignment, and no initializer, gives the variable its value.
    pub fn is_assigned_once(&self, symbol: SymbolId) -> bool {
        let scoping = self.semantic.scoping();

        let declaration = scoping.symbol_declaration(symbol);
        let has_no_initializer = match self.semantic.nodes().kind(declaration) {
            AstKind::VariableDeclarator(declarator) => declarator.init.is_none(),
            _ => false,
        };

        let writes = scoping
            .get_resolved_references(symbol)
            .filter(|reference| reference.is_write());
        has_no_initializer && writes.count() == 1
    }
}

pub fn binding_symbol(pattern: &BindingPattern) -> Option<SymbolId> {
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => identifier.symbol_id.get(),
        _ => None,
    }
}

pub fn binding_name<'a>(pattern: &BindingPattern<'a>) -> Option<&'a str> {
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => Some(identifier.name.as_str()),
        _ => None,
    }
}

/// Whether the expression is the bare identifier `name`.
pub fn is_named(expression: &Expression, name: &str) -> bool {
    matches!(expression, Expression::Identifier(identifier) if identifier.name == name)
}
