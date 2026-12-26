//! The frame: the object the dispatcher builds first and hands to every handler.

use oxc::ast::ast::*;
use oxc::ast_visit::{Visit, walk};

use crate::extract::names;
use crate::syntax::binding_name;

/// The names this build gives the properties of a frame.
#[derive(Debug, Clone, Copy)]
pub struct Fields<'a> {
    pub ip: &'a str,
    pub parent: &'a str,
    pub boundary: &'a str,
    pub registers: &'a str,
    pub tries: &'a str,
    pub pending: &'a str,
}

impl Fields<'_> {
    /// The name handler source gives the property.
    pub fn stable_name(&self, property: &str) -> Option<&'static str> {
        let names = [
            (self.ip, names::FRAME_IP),
            (self.parent, names::FRAME_PARENT),
            (self.boundary, names::FRAME_BOUNDARY),
            (self.registers, names::FRAME_REGISTERS),
            (self.tries, names::FRAME_TRIES),
            (self.pending, names::FRAME_PENDING),
        ];
        names
            .into_iter()
            .find(|(build, _)| *build == property)
            .map(|(_, stable)| stable)
    }
}

/// The frame as the dispatcher builds it: its variable, and the property each part lands in.
pub struct FrameObject<'a> {
    pub name: &'a str,
    pub ip: &'a str,
    pub parent: &'a str,
    pub boundary: &'a str,
    pub arrays: Vec<&'a str>,
}

impl<'a> FrameObject<'a> {
    /// A dispatcher takes six parameters and puts three of them into an object with six properties,
    /// the first object it builds.
    pub fn of(function: &Function<'a>) -> Option<Self> {
        let parameters: Vec<&str> = function
            .params
            .items
            .iter()
            .filter_map(|parameter| binding_name(&parameter.pattern))
            .collect();
        let [ip, parent, _, _, _, boundary] = parameters.as_slice() else {
            return None;
        };

        let mut first_object = FirstObject::default();
        first_object.visit_function_body(function.body.as_ref()?);
        let (name, properties) = first_object.found?;
        if properties.len() != 6 {
            return None;
        }

        let holding = |parameter: &str| {
            properties
                .iter()
                .find(|(_, value)| *value == PropertyValue::Name(parameter))
                .map(|(property, _)| *property)
        };
        let arrays = properties
            .iter()
            .filter(|(_, value)| *value == PropertyValue::Array)
            .map(|(property, _)| *property)
            .collect();

        Some(Self {
            name,
            ip: holding(ip)?,
            parent: holding(parent)?,
            boundary: holding(boundary)?,
            arrays,
        })
    }
}

/// The first object literal a variable is given, by declaration or by assignment.
#[derive(Default)]
struct FirstObject<'a> {
    found: Option<(&'a str, Vec<(&'a str, PropertyValue<'a>)>)>,
}

#[derive(PartialEq)]
enum PropertyValue<'a> {
    Name(&'a str),
    Array,
    Other,
}

impl<'a> FirstObject<'a> {
    fn offer(&mut self, variable: &'a str, value: &Expression<'a>) {
        if self.found.is_none()
            && let Expression::ObjectExpression(object) = value
        {
            let properties = object.properties.iter().filter_map(property);
            self.found = Some((variable, properties.collect()));
        }
    }
}

impl<'a> Visit<'a> for FirstObject<'a> {
    fn visit_variable_declarator(&mut self, declarator: &VariableDeclarator<'a>) {
        if let Some(variable) = binding_name(&declarator.id)
            && let Some(value) = &declarator.init
        {
            self.offer(variable, value);
        }

        walk::walk_variable_declarator(self, declarator);
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left {
            self.offer(target.name.as_str(), &assignment.right);
        }

        walk::walk_assignment_expression(self, assignment);
    }
}

fn property<'a>(property: &ObjectPropertyKind<'a>) -> Option<(&'a str, PropertyValue<'a>)> {
    let ObjectPropertyKind::ObjectProperty(property) = property else {
        return None;
    };
    let PropertyKey::StaticIdentifier(key) = &property.key else {
        return None;
    };

    let value = match &property.value {
        Expression::Identifier(value) => PropertyValue::Name(value.name.as_str()),
        Expression::ArrayExpression(_) => PropertyValue::Array,
        _ => PropertyValue::Other,
    };
    Some((key.name.as_str(), value))
}
