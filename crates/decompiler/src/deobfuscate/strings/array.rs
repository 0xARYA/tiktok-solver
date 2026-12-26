use oxc::ast::AstKind;
use oxc::ast::ast::*;
use oxc::semantic::SymbolId;

use super::cipher::Cipher;
use crate::syntax::{Script, binding_symbol};

/// Decoded strings and the variable that holds them.
pub struct StringArray {
    pub variable: SymbolId,
    pub entries: Vec<String>,
}

impl StringArray {
    pub fn all(script: &Script) -> Vec<Self> {
        script
            .semantic
            .nodes()
            .iter()
            .filter_map(|node| match node.kind() {
                AstKind::VariableDeclarator(declarator) => Self::read(script, declarator),
                _ => None,
            })
            .collect()
    }

    /// `var strings = ["...", ...].map(decoder)`
    fn read(script: &Script, declarator: &VariableDeclarator) -> Option<Self> {
        let Some(Expression::CallExpression(call)) = &declarator.init else {
            return None;
        };
        let Expression::StaticMemberExpression(callee) = &call.callee else {
            return None;
        };
        let (Expression::ArrayExpression(array), [Argument::FunctionExpression(decoder)]) =
            (&callee.object, call.arguments.as_slice())
        else {
            return None;
        };
        if callee.property.name != "map" {
            return None;
        }

        let variable = binding_symbol(&declarator.id)?;
        let cipher = Cipher::from_decoder(decoder)?;
        let entries: Vec<String> = array
            .elements
            .iter()
            .map(|element| match element {
                ArrayExpressionElement::StringLiteral(entry) => {
                    Some(cipher.decode(entry.value.as_str()?))
                }
                _ => None,
            })
            .collect::<Option<_>>()?;

        (!script.is_reassigned(variable)).then_some(Self { variable, entries })
    }
}
