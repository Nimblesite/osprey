//! Canonical ASTs compared without where they were written, for the tests of two crates.

use serde_json::Value;

/// `tree` with every source coordinate dropped, so trees written at
/// different places compare equal exactly when they mean the same.
pub(crate) fn placeless(tree: &Value) -> Value {
    match tree {
        Value::Object(fields)
            if fields.len() == 2
                && fields.contains_key("line")
                && fields.contains_key("column") =>
        {
            Value::Null
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), placeless(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(placeless).collect()),
        other => other.clone(),
    }
}
