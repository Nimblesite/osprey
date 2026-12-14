//! JSON text carried through the checker protocol exactly as it was written.
//! Implements [TYPES-DISCIPLINE-PROTOCOL-AST]: the members of an AST node
//! stay in schema order, which is source order for an expression's parts, so
//! a checker walks a tree in the order its author wrote it.

use serde_json::value::RawValue;

/// One JSON document, kept as its text.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Tree(Box<RawValue>);

impl Tree {
    /// `text` as a document; text that is not JSON is `null`, which no
    /// reader takes for a program.
    #[must_use]
    pub fn new(text: String) -> Self {
        Self(RawValue::from_string(text).unwrap_or_else(|_| RawValue::NULL.to_owned()))
    }

    /// The document as written.
    #[must_use]
    pub fn text(&self) -> &str {
        self.0.get()
    }
}

impl PartialEq for Tree {
    fn eq(&self, other: &Self) -> bool {
        self.text() == other.text()
    }
}

impl Eq for Tree {}
