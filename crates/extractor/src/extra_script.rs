mod arithmetic;
mod numbering;

use decompiler::{Program, Script};
use oxc::allocator::Allocator;
use oxc::ast::AstKind;
use oxc::ast::ast::*;
use signer::ExtraScript;

use crate::error::{Error, Result};
use crate::settings::Settings;

/// What a script names its proof when it announces it.
const PROOF: &str = "computeExProof";

/// The script the server's settings point to, `webmssdk_ex.js`.
#[derive(Debug, Clone, Copy)]
pub struct ExtraSource<'a> {
    pub source: &'a str,
    pub settings: &'a Settings,
}

pub fn read(extra: ExtraSource) -> Result<ExtraScript> {
    let program = Program::read(extra.source)?.decompile()?;
    let allocator = Allocator::default();
    let script = Script::parse(&allocator, &program)?;

    let Settings {
        server_proof,
        issued_at,
        ..
    } = extra.settings.clone();
    if !program.contains(PROOF) {
        return Ok(ExtraScript {
            scm_version: "0".into(),
            seed: 0,
            proof: Vec::new(),
            server_proof,
            issued_at,
            numbering: None,
        });
    }

    let announcement = script
        .semantic
        .nodes()
        .iter()
        .find_map(|node| match node.kind() {
            AstKind::ObjectExpression(object) => Announcement::read(object),
            _ => None,
        })
        .ok_or(Error::NotFound("announced proof"))?;
    let proof =
        function_named(&script, announcement.proof).ok_or(Error::NotFound("proof function"))?;

    Ok(ExtraScript {
        scm_version: announcement.scm_version.into(),
        seed: announcement.seed,
        proof: arithmetic::steps(&script, proof)
            .ok_or(Error::NotFound("readable proof function"))?,
        server_proof,
        issued_at,
        numbering: Some(numbering::read(&script).ok_or(Error::NotFound("numbered report"))?),
    })
}

/// `{ computeExProof: proof, exBundleSeed: 9896, exScmVersion: "1.0.0.3085" }`
struct Announcement<'a> {
    proof: &'a IdentifierReference<'a>,
    seed: u32,
    scm_version: &'a str,
}

impl<'a> Announcement<'a> {
    fn read(object: &'a ObjectExpression<'a>) -> Option<Self> {
        let value = |name| {
            object
                .properties
                .iter()
                .filter_map(ObjectPropertyKind::as_property)
                .find(|property| property.key.is_specific_static_name(name))
                .map(|property| &property.value)
        };

        let Expression::Identifier(proof) = value(PROOF)? else {
            return None;
        };
        let Expression::NumericLiteral(seed) = value("exBundleSeed")? else {
            return None;
        };
        let Expression::StringLiteral(scm_version) = value("exScmVersion")? else {
            return None;
        };

        Some(Self {
            proof,
            seed: seed.value as u32,
            scm_version: scm_version.value.as_str()?,
        })
    }
}

/// The function a name stands for, directly or as the only value its variable is given.
fn function_named<'a>(script: &Script<'a>, name: &IdentifierReference) -> Option<&'a Function<'a>> {
    let symbol = script.symbol(name)?;
    let scoping = script.semantic.scoping();
    let nodes = script.semantic.nodes();

    if let AstKind::Function(function) = nodes.kind(scoping.symbol_declaration(symbol)) {
        return Some(function);
    }
    if !script.is_assigned_once(symbol) {
        return None;
    }

    let write = scoping
        .get_resolved_references(symbol)
        .find(|reference| reference.is_write())?;
    let AstKind::AssignmentExpression(assignment) = nodes.parent_kind(write.node_id()) else {
        return None;
    };
    let Expression::Identifier(value) = &assignment.right else {
        return None;
    };

    function_named(script, value)
}
