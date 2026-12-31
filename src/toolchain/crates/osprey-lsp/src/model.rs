//! The engine's neutral query/report vocabulary.
//!
//! These types keep `lsp_types` out of the engine: the server layer maps them
//! to the wire protocol. The same vocabulary can back an MCP surface, honouring
//! lspkit's "one engine, two surfaces" contract.

use lspkit::vfs::DocumentUri;
use lspkit_server::Diagnostic;

use crate::analysis::SymbolInfo;

/// A zero-based, half-open `(start_line, start_char, end_line, end_char)` span
/// in the selected position encoding.
pub(crate) type Span = (u32, u32, u32, u32);

/// A position inside a document, as supplied by the editor.
#[derive(Debug, Clone)]
pub(crate) struct At {
    /// Target document.
    pub(crate) uri: DocumentUri,
    /// Zero-based line.
    pub(crate) line: u32,
    /// Zero-based character offset (selected encoding).
    pub(crate) character: u32,
}

/// An analysis request answered by [`crate::engine::OspreyEngine`].
#[derive(Debug, Clone)]
pub(crate) enum Query {
    /// Diagnostics for a document.
    Diagnostics(DocumentUri),
    /// The diagnostics of an open document with the proof they still owe.
    Proof(DocumentUri),
    /// Safe edits for current diagnostics in a document.
    CodeActions {
        /// The open document to analyze.
        uri: DocumentUri,
        /// The editor selection, in the negotiated encoding.
        range: Span,
        /// Requested action-kind prefixes; empty means all kinds.
        only: Vec<String>,
        /// The author asked: the editor itself asks at every cursor move.
        invoked: bool,
    },
    /// Document outline.
    Symbols(DocumentUri),
    /// Hover markdown at a position.
    Hover(At),
    /// Definition location(s) for the identifier at a position.
    Definition(At),
    /// Handler arms implementing the effect operation at a position.
    /// Implements [LSP-IMPLEMENTATIONS-EFFECT-HANDLERS].
    Implementation(At),
    /// All references to the identifier at a position.
    References {
        /// Where the cursor is.
        at: At,
        /// Whether to include the declaration itself.
        include_declaration: bool,
    },
    /// Signature help for the enclosing call at a position.
    SignatureHelp(At),
    /// Completion items at a position. Position-bearing because the answer
    /// depends on where the cursor is: a type annotation, a `receiver.` field
    /// and a declaration head admit entirely different lists.
    /// Implements [LSP-COMPLETION-CONTEXT].
    Completion(At),
}

/// A located span within a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Location {
    /// The document URI as a string.
    pub(crate) uri: String,
    /// The span within the document.
    pub(crate) span: Span,
}

/// Rendered signature help for one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SignatureInfo {
    /// Effect requirements shown separately from the written signature.
    pub(crate) documentation: Option<String>,
    /// Full signature label, e.g. `fn add(a: int, b: int) -> int`.
    pub(crate) label: String,
    /// Per-parameter labels, e.g. `a: int`.
    pub(crate) parameters: Vec<String>,
    /// Zero-based index of the active parameter.
    pub(crate) active_parameter: u32,
}

/// What sort of thing a completion item inserts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompletionKind {
    /// A language keyword.
    Keyword,
    /// A function.
    Function,
    /// A variable / `let` binding.
    Variable,
    /// A type or effect.
    Type,
}

/// A single completion suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompletionItem {
    /// Supplemental Markdown, including inferred effect requirements.
    pub(crate) documentation: Option<String>,
    /// Insert/display label.
    pub(crate) label: String,
    /// Item category.
    pub(crate) kind: CompletionKind,
    /// Short detail line.
    pub(crate) detail: Option<String>,
    /// Snippet to insert (when richer than `label`).
    pub(crate) insert_text: Option<String>,
}

/// The payload produced for a [`Query`].
#[derive(Debug, Clone)]
pub(crate) enum Report {
    /// Result of [`Query::Diagnostics`].
    Diagnostics(Vec<Diagnostic>),
    /// A proof that a change or its time limit ended.
    Unproved,
    /// Versioned source edits for current diagnostics.
    CodeActions(Vec<CodeAction>),
    /// Result of [`Query::Symbols`].
    Symbols(Vec<SymbolInfo>),
    /// Result of [`Query::Hover`] — markdown, or `None`.
    Hover(Option<String>),
    /// Result of definition, implementation, and references queries.
    Locations(Vec<Location>),
    /// Result of [`Query::SignatureHelp`].
    Signature(Option<SignatureInfo>),
    /// Result of [`Query::Completion`].
    Completion(Vec<CompletionItem>),
}

/// Errors the engine can return.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub(crate) enum EngineError {
    /// The engine has been shut down and refuses further work.
    #[error("engine has shut down")]
    ShuttingDown,
}

/// One precise source edit in the selected position encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextChange {
    pub(crate) range: Span,
    pub(crate) new_text: String,
}

/// A source action tied to the exact open-document version it was checked on.
#[derive(Debug, Clone)]
pub(crate) struct CodeAction {
    pub(crate) title: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) uri: String,
    pub(crate) version: i32,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) edits: Vec<TextChange>,
}
