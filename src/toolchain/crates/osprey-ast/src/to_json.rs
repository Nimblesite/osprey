//! JSON encoding of the canonical AST ([VERIFY-EMBEDDING-AST]): the leaves and
//! containers written by hand, every node generated from the schema into
//! `model_json.rs`. The rendering is deterministic — fields in schema order,
//! no whitespace — so equal trees give equal bytes.

use crate::json::{quoted, Escaping};
use std::fmt::Write as _;

/// A value with one JSON rendering.
pub trait ToJson {
    /// Append this value's JSON to `out`.
    fn to_json(&self, out: &mut String);
}

/// The JSON text of `value`.
#[must_use]
pub fn rendered(value: &dyn ToJson) -> String {
    let mut out = String::new();
    value.to_json(&mut out);
    out
}

/// Append one object: `kind` first when the value is a union variant, then
/// each field in the order given.
pub(crate) fn object(out: &mut String, kind: Option<&str>, fields: &[(&str, &dyn ToJson)]) {
    out.push('{');
    let kind = kind.map(|name| ("kind", name.to_owned()));
    let tag = kind.iter().map(|(key, name)| (*key, dynamic(name)));
    for (index, (key, value)) in tag.chain(fields.iter().copied()).enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&quoted(key, Escaping::Standard));
        out.push(':');
        value.to_json(out);
    }
    out.push('}');
}

fn dynamic<T: ToJson>(value: &T) -> &dyn ToJson {
    value
}

fn array<'a>(out: &mut String, items: impl Iterator<Item = &'a dyn ToJson>) {
    out.push('[');
    for (index, item) in items.enumerate() {
        if index > 0 {
            out.push(',');
        }
        item.to_json(out);
    }
    out.push(']');
}

fn display(out: &mut String, value: impl std::fmt::Display) {
    write!(out, "{value}").unwrap_or_default();
}

impl ToJson for String {
    fn to_json(&self, out: &mut String) {
        out.push_str(&quoted(self, Escaping::Standard));
    }
}

impl ToJson for bool {
    fn to_json(&self, out: &mut String) {
        display(out, self);
    }
}

impl ToJson for i64 {
    fn to_json(&self, out: &mut String) {
        display(out, self);
    }
}

impl ToJson for u32 {
    fn to_json(&self, out: &mut String) {
        display(out, self);
    }
}

/// JSON has no spelling for a non-finite number: it is written as the string
/// Rust prints (`NaN`, `inf`, `-inf`), never as a number it is not.
impl ToJson for f64 {
    fn to_json(&self, out: &mut String) {
        if self.is_finite() {
            display(out, self);
        } else {
            self.to_string().to_json(out);
        }
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn to_json(&self, out: &mut String) {
        match self {
            Some(value) => value.to_json(out),
            None => out.push_str("null"),
        }
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn to_json(&self, out: &mut String) {
        array(out, self.iter().map(dynamic));
    }
}

/// A boxed node is where the tree recurses, so this is where the stack grows.
impl<T: ToJson> ToJson for Box<T> {
    fn to_json(&self, out: &mut String) {
        crate::with_stack(|| self.as_ref().to_json(out));
    }
}

impl<A: ToJson, B: ToJson> ToJson for (A, B) {
    fn to_json(&self, out: &mut String) {
        array(out, [dynamic(&self.0), dynamic(&self.1)].into_iter());
    }
}
