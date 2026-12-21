//! The checker protocol of [TYPES-DISCIPLINE-PROTOCOL] (spec 0050): one JSON
//! request line on the checker's stdin, one JSON response line on its stdout.
//! Version 2 added `imports[]` to the request and `omitted[]` to each import.
//! Version 3 added the module's canonical AST with its comments
//! ([VERIFY-EMBEDDING-AST]) and the `effect_disciplines` tags of
//! [VERIFY-EFFECTS-ANYWHERE]. A checker answering an older version is refused
//! rather than misread.

use crate::{ProjectConfig, SourceFile};
use osprey_syntax::{Flavor, SyntaxError};

/// The protocol version this compiler speaks; a checker answering another is
/// a `discipline-error`.
pub const VERSION: u64 = 3;

/// The request `mode` that checks a module and erases it.
pub const MODULE: &str = "module";

/// The request `mode` that judges only a module's uses of the imports whose
/// `facts` the checker wrote ([TYPES-DISCIPLINE-FACTS]).
pub const CALLER: &str = "caller";

pub use super::protocol_model::{
    Ast, Comment, Diagnostic, Erased, Import, Module, Options, Request, Response,
};

impl Ast {
    /// The AST of `source` in `flavor`, as a checker receives it and as
    /// `osprey <file> --ast-json` prints it.
    ///
    /// # Errors
    /// The first syntax error of a source its flavor's frontend cannot parse.
    pub fn parse(source: &str, flavor: Flavor) -> Result<Self, SyntaxError> {
        let parsed = osprey_syntax::parse_program_with_flavor(source, flavor);
        if let Some(error) = parsed.errors.into_iter().next() {
            return Err(error);
        }
        let program = osprey_ast::canonical::normalized(&parsed.program);
        let program = osprey_ast::to_json::rendered(&program);
        Ok(Self {
            program: super::tree::Tree::new(program),
            comments: comments(source, flavor),
        })
    }

    /// The single line `--ast-json` prints.
    ///
    /// # Errors
    /// Serialization of plain values cannot fail; the error is kept typed.
    pub fn to_line(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|error| error.to_string())
    }
}

fn comments(source: &str, flavor: Flavor) -> Vec<Comment> {
    osprey_syntax::comments::comments(source, flavor)
        .into_iter()
        .map(|comment| Comment {
            line: comment.position.line,
            column: comment.position.column,
            text: comment.text,
        })
        .collect()
}

impl Request {
    /// The request for `source`, carrying the export signatures of what it
    /// imports, in dependency order.
    #[must_use]
    pub fn new(source: &SourceFile, config: &ProjectConfig, imports: Vec<Import>) -> Self {
        Self::in_mode(MODULE, source, config, imports)
    }

    /// The `caller` request for `source`, a module of another discipline
    /// that imports modules this checker wrote `facts` for
    /// ([TYPES-DISCIPLINE-FACTS]).
    #[must_use]
    pub fn caller(source: &SourceFile, config: &ProjectConfig, imports: Vec<Import>) -> Self {
        Self::in_mode(CALLER, source, config, imports)
    }

    fn in_mode(
        mode: &str,
        source: &SourceFile,
        config: &ProjectConfig,
        imports: Vec<Import>,
    ) -> Self {
        Self {
            version: VERSION,
            mode: mode.to_string(),
            module: Module {
                path: crate::paths::plain_text(&source.path),
                flavor: source.flavor.to_string(),
                source: source.source.clone(),
                ast: Ast::parse(&source.source, source.flavor).ok(),
            },
            imports,
            options: Options {
                project_root: crate::paths::plain_text(&config.directory),
                cache_dir: crate::paths::plain_text(&crate::paths::discipline_cache(
                    &config.directory,
                )),
                compiler: crate::paths::plain_text(&crate::compiler_binary()),
            },
        }
    }

    /// The single request line.
    ///
    /// # Errors
    /// Serialization of plain strings cannot fail; the error is kept typed.
    pub fn to_line(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|error| error.to_string())
    }
}

impl Response {
    /// Parse the response line, checking the version and result words.
    ///
    /// # Errors
    /// Malformed JSON, a missing field, an unsupported version or an unknown
    /// result word are each reported with the text that caused them.
    pub fn parse(line: &str) -> Result<Self, String> {
        let response: Self = serde_json::from_str(line.trim())
            .map_err(|error| format!("answered with malformed JSON ({error})"))?;
        if response.version != VERSION {
            return Err(format!(
                "answered protocol version {} but this compiler speaks {VERSION}",
                response.version
            ));
        }
        match response.result.as_str() {
            "accepted" | "rejected" => Ok(response),
            other => Err(format!("answered with unknown result `{other}`")),
        }
    }

    /// Whether the checker accepted the module.
    #[must_use]
    pub fn accepted(&self) -> bool {
        self.result == "accepted"
    }
}
