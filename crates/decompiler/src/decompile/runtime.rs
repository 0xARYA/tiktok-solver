//! Helpers the decompiled program calls.
//!
//! Their names are spelled so that no page defines them: native handler code names globals
//! such as `define` freely, and a helper of the same name would take their place.

pub const LOOKUP: &str = "vm_lookup";
pub const KEYS: &str = "vm_keys";
pub const DEFINE: &str = "vm_define";

/// `GLOBAL` is the bundle's global object.
pub const HELPERS: &str = r#"function vm_lookup(name) {
  if (!(name in GLOBAL)) throw new ReferenceError(name + " is not defined");
  return GLOBAL[name];
}
function vm_keys(object) {
  var names = [];
  for (var name in object) names.push(name);
  return names;
}
function vm_define(object, key, value) {
  Object.defineProperty(object, key, { value: value, writable: true, configurable: true, enumerable: true });
}
function type_of(value) {
  return typeof value;
}"#;
