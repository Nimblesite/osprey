//! Flavor-agnostic frontend entry: source text in, canonical [`Program`] out.
//!
//! This crate hosts **flavor** folders that each parse a source surface and
//! lower it to the one shared [`osprey_ast::Program`]: [`default`] (C-style
//! braces, tree-sitter), [`ml`] (layout, curry-by-default, hand-written),
//! [`python`] (a typed Python syntax subset, tree-sitter), [`typescript`] and
//! [`dart`] (typed subsets of each).
//! Everything in this module is flavor-neutral — the [`Flavor`] selector, the
//! [`Parsed`] result, and the dispatch that routes source to a flavor's
//! frontend. Past lowering, nothing may tell the flavors apart
//! ([FLAVOR-BOUNDARY], docs/specs/language/0023-LanguageFlavors.md). `parse_program` is
//! the public entry; errors are collected, never fatal, so the frontend never
//! panics on bad input and always produces a best-effort AST.

use osprey_ast::{Position, Program};

/// The decimal magnitude of `i64::MIN`. One larger than `i64::MAX`, so it is a
/// valid literal ONLY under a unary minus — every flavor accepts exactly that
/// spelling and rejects every other use, so a twin pair agrees on the full int
/// domain ([ARITH-NEG-LITERAL], [FLAVOR-IR-EQUIV]).
pub(crate) const I64_MIN_MAGNITUDE: &str = "9223372036854775808";

/// A required `token` absent at `place` (" in this match arm", or ""), and
/// the fix, in every flavor.
pub(crate) fn missing(token: &str, place: &str) -> String {
    let article = if token.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "An"
    } else {
        "A"
    };
    format!("{article} `{token}` is missing{place}. Add it, or check the code just before it.")
}

/// A grammar node tree-sitter found absent: a rule name (`identifier`) reads
/// as words, a literal token as [`missing`].
pub(crate) fn missing_node(kind: &str) -> String {
    if !kind.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
        return missing(kind, " here");
    }
    let named = kind.replace("identifier", "name").replace('_', " ");
    let article = if named.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "An"
    } else {
        "A"
    };
    format!("{article} {named} is missing here. Add it, or check the code just before it.")
}

/// A `construct` the `flavor` frontend has no Osprey form for, in every flavor.
pub(crate) fn unsupported(flavor: &str, construct: &str) -> String {
    format!("Osprey's {flavor} flavor does not support {construct}. Rewrite this code without it.")
}

/// Code no flavor's parser can read, near `snippet`, in every flavor.
pub(crate) fn unreadable_near(snippet: &str) -> String {
    format!("Osprey cannot read the code near `{snippet}`. Check for a missing or extra bracket, comma, operator or keyword.")
}

/// An integer literal no 64-bit `int` can hold, in every flavor.
pub(crate) fn int_out_of_range(literal: &str) -> String {
    format!(
        "The integer literal `{literal}` does not fit in a 64-bit `int`. Use a value in its range."
    )
}

/// A float literal no 64-bit float can hold, in every flavor.
pub(crate) fn float_out_of_range(literal: &str) -> String {
    format!("The float literal `{literal}` is too large for a 64-bit float. Use a smaller value.")
}

/// What either flavor reports for `1.0e30`: exponent notation is not a literal
/// ([LEX-NUMBER-EXPONENT]).
pub(crate) fn exponent_not_accepted(literal: &str) -> String {
    format!("Osprey does not accept exponent notation such as `{literal}`. Write the number out in full.")
}

/// What ML reports for a `match` whose arms sit on their own lines inside
/// brackets, where layout is off ([FLAVOR-ML-MATCH-IN-BRACKETS]).
pub(crate) const MATCH_IN_BRACKETS: &str = "This `match` is inside brackets, which turn off indentation, so its arms cannot go on their own lines. Move the `match` into a named function, or out of the brackets.";

/// The byte length of the exponent-notation literal (`1.0e30`, `1e-9`,
/// `2.5E+3`) at the start of `text`, if one is there ([LEX-NUMBER-EXPONENT]).
pub(crate) fn exponent_literal_len(text: &[u8]) -> Option<usize> {
    let digits = |from: usize| {
        text.get(from..).map_or(0, |rest| {
            rest.iter().take_while(|b| b.is_ascii_digit()).count()
        })
    };
    let mut end = digits(0);
    if end > 0 && text.get(end) == Some(&b'.') && digits(end + 1) > 0 {
        end += 1 + digits(end + 1);
    }
    if end == 0 || !matches!(text.get(end), Some(b'e' | b'E')) {
        return None;
    }
    end += 1;
    if matches!(text.get(end), Some(b'+' | b'-')) {
        end += 1;
    }
    let exponent = digits(end);
    (exponent > 0).then_some(end + exponent)
}

/// What a `handle` outside any block reports, in either flavor: it governs the
/// rest of its containing block, so it needs one. Implements [EFFECTS-HANDLE-REST].
pub(crate) const HANDLE_NEEDS_A_BLOCK: &str =
    "This `handle` is not inside a block, so there is no code for it to handle. Put it in a block before the code it handles, or use `handler` to build a handler value.";

/// What a `handle` with no body and nothing after it reports, in either flavor.
pub(crate) const NOTHING_TO_HANDLE: &str =
    "This `handle` has no code after it to handle. Put the statements it handles after it.";

/// A `use` with no enclosing block, in either flavor. Implements [BLOCK-USE-REJECT].
pub(crate) const USE_NEEDS_A_BLOCK: &str =
    "This `use` is not inside a block, so there is no rest of the block to pass to its call. Put it in a block before the steps it runs.";

/// A `use` on the last line of its block, in either flavor.
pub(crate) const USE_NEEDS_A_REST: &str = "This `use` has no code after it, but its callback is the rest of the block. Put the steps it runs after it.";

/// A `use` whose right-hand side is not a call, in either flavor.
pub(crate) const USE_NEEDS_A_CALL: &str = "This `use` has no call after `<-`. Write one, such as `use x <- andThen(step())`; the rest of the block becomes its last argument.";

mod annotation_edits;
#[cfg(test)]
mod annotation_edits_tests;
mod binding_ranges;
mod clojure;
pub(crate) mod closing_runs;
pub mod comments;
mod dart;
mod default;
mod desugar;
mod docparse;
#[cfg(test)]
mod exponent_literal_tests;
mod file_header;
mod fragment_ranges;
mod kernel;
#[cfg(test)]
mod match_in_brackets_tests;
mod ml;
mod nodes;
mod positional;
mod prose;
mod python;
mod signed_int;
mod strings;
pub use strings::column_byte;
#[cfg(test)]
mod test_support;
mod typescript;

pub use annotation_edits::{annotation_edits, AnnotationEdit, AnnotationTarget, SourceEdit};
pub use binding_ranges::{binding_ranges, binding_scope, BindingKind, BindingRange};
pub use closing_runs::{closing_runs, ClosingRun, MIN_CLOSING_RUN};
pub(crate) use default::parse_tree;
pub use ml::{ml_line_layout, DEEPER_LINE_FIX};
pub use prose::prose_ranges;
pub use python::parse_python_tree;
pub(crate) use signed_int::signed_int;

/// A syntax error located in the source (an ERROR/MISSING node from tree-sitter).
#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    /// Human-readable description of what went wrong at this location.
    pub message: String,
    /// Source location (line/column) where the error was detected.
    pub position: Position,
}

/// Bound recursive frontend work before lowering. Implements [FAILURE-EXPLICIT].
pub(crate) const MAX_SYNTAX_DEPTH: usize = 512;

pub(crate) fn nesting_error(position: Position) -> SyntaxError {
    SyntaxError {
        message:
            "This code is nested too deeply for Osprey to read. Split it into smaller functions."
                .to_owned(),
        position,
    }
}

/// Walk the CST without consuming the Rust stack, including unnamed grouping nodes.
pub(crate) fn check_tree_depth(root: tree_sitter::Node<'_>) -> Result<(), SyntaxError> {
    let mut cursor = root.walk();
    let mut depth = 0;
    loop {
        if depth > MAX_SYNTAX_DEPTH {
            let point = cursor.node().start_position();
            return Err(nesting_error(Position {
                line: u32::try_from(point.row + 1).unwrap_or(u32::MAX),
                column: u32::try_from(point.column).unwrap_or(u32::MAX),
            }));
        }
        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Ok(());
            }
            depth -= 1;
        }
    }
}

/// A source **flavor**: a parser-and-lowering profile over the one shared
/// language core. Every flavor converges on the same canonical [`Program`]
/// before any semantic analysis runs, so nothing past lowering may inspect
/// which flavor produced a program. Implements [FLAVOR-BOUNDARY],
/// [FLAVOR-FRONTEND] (docs/specs/language/0023-LanguageFlavors.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flavor {
    /// C-style braces, parens-and-named-argument calls, explicit currying. The
    /// language defined by specs 0001–0022; today's fully-implemented frontend.
    #[default]
    Default,
    /// Layout (offside-rule) blocks, whitespace application, curry-by-default.
    /// Surface specified in spec 0024.
    Ml,
    /// Python concrete syntax with the same Osprey types, effects and runtime.
    /// Implements [FLAVOR-PYTHON-BOUNDARY].
    Python,
    /// TypeScript 7 concrete syntax with the same Osprey types, effects and
    /// runtime, and no JavaScript engine. Implements [FLAVOR-TS-BOUNDARY].
    TypeScript,
    /// Dart 3 concrete syntax with the same Osprey types, effects and runtime,
    /// and no Dart VM.
    Dart,
    /// Clojure concrete syntax, whose values are Osprey's `any`, and no JVM.
    /// Implements [FLAVOR-CLOJURE-BOUNDARY].
    Clojure,
}

impl std::fmt::Display for Flavor {
    /// The canonical lowercase name used by the `--flavor` flag, the
    /// `// osprey: flavor=` marker, and diagnostics.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Flavor::Default => "default",
            Flavor::Ml => "ml",
            Flavor::Python => "python",
            Flavor::TypeScript => "typescript",
            Flavor::Dart => "dart",
            Flavor::Clojure => "clojure",
        })
    }
}

impl std::str::FromStr for Flavor {
    type Err = String;

    /// Parse a flavor name (`default` | `ml` | `python` | `typescript` | `dart` | `clojure`). Unknown names are an error so a
    /// typo fails loudly instead of silently selecting the Default frontend.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "default" => Ok(Flavor::Default),
            "ml" => Ok(Flavor::Ml),
            "python" => Ok(Flavor::Python),
            "typescript" => Ok(Flavor::TypeScript),
            "dart" => Ok(Flavor::Dart),
            "clojure" => Ok(Flavor::Clojure),
            other => Err(format!(
                "unknown flavor '{other}' (available: default, ml, python, typescript, dart, clojure)"
            )),
        }
    }
}

/// The result of lowering: the program plus any syntax errors. Errors being
/// non-empty does not prevent producing a best-effort tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// The lowered program (best-effort even when errors are present).
    pub program: Program,
    /// Syntax errors discovered while parsing; empty on a clean parse.
    pub errors: Vec<SyntaxError>,
    /// The flavor this source was parsed under. Carried for diagnostic
    /// rendering only — no semantic phase may branch on it ([FLAVOR-BOUNDARY]).
    pub flavor: Flavor,
}

/// Parse Osprey source into a typed [`Program`] using the **Default** flavor.
///
/// The signature is unchanged so every existing caller is unaffected: Default
/// stays the default API. Implements [FLAVOR-FRONTEND].
#[must_use]
pub fn parse_program(source: &str) -> Parsed {
    parse_program_with_flavor(source, Flavor::Default)
}

/// Parse Osprey source under an explicit [`Flavor`], dispatching to that
/// flavor's frontend. Every frontend produces the same canonical [`Program`];
/// they meet at the AST and are indistinguishable from there on.
/// Implements [FLAVOR-FRONTEND], [FLAVOR-BOUNDARY].
#[must_use]
pub fn parse_program_with_flavor(source: &str, flavor: Flavor) -> Parsed {
    match flavor {
        Flavor::Default => default::parse(source),
        Flavor::Ml => ml::parse_ml(source),
        Flavor::Python => python::parse(source),
        Flavor::TypeScript => typescript::parse(source),
        Flavor::Dart => dart::parse(source),
        Flavor::Clojure => clojure::parse(source),
    }
}

/// Parse one file of a project for advice about its own text. Whether two names
/// share a Dart collection ([FLAVOR-DART-COLLECTION-ALIASES]) takes the types of
/// the whole project, whose parse checks it, so it is not checked again here.
#[must_use]
pub fn parse_program_for_advice(source: &str, flavor: Flavor) -> Parsed {
    match flavor {
        Flavor::Dart => dart::parse_alone(source, false),
        _ => parse_program_with_flavor(source, flavor),
    }
}

pub use dart::{library::DartLibrary, DartLibraryBatch, EntryHandlers};

/// How an outline shows the declarations of `program`: for a Clojure file, the
/// name its author gave each, or `None` for one the compiler made. `None` as a
/// whole where every declaration already has the name it was written with.
#[must_use]
pub fn outline_names(program: &Program) -> Option<fn(&str) -> Option<String>> {
    clojure::is_lowered(program).then_some(clojure::written_name)
}

/// Whether `namespace` is one a flavor bundles its own runtime under.
#[must_use]
pub fn is_bundled_namespace(namespace: &str) -> bool {
    [dart::BUNDLED_NAMESPACE, clojure::BUNDLED_NAMESPACE].contains(&namespace)
}

/// Lower Dart libraries and return the joined source text for library owners.
/// `entry_namespace` is the namespace the project gives a source that names
/// none, so a library can name what such a source declares.
#[must_use]
pub fn parse_dart_library_batch(
    sources: &[(&str, Option<DartLibrary<'_>>)],
    entry_namespace: Option<&str>,
) -> DartLibraryBatch {
    dart::parse_project(sources, entry_namespace)
}

/// The value of a leading `// osprey: flavor=<name>` marker (`# osprey:
/// flavor=python` for Python; the space-less spellings are accepted too), if
/// the source has one. Only comments and blank lines may precede it, so flavor
/// selection never depends on a deep scan. Implements [FLAVOR-SELECT],
/// [FLAVOR-PYTHON-SELECT].
pub fn flavor_marker(source: &str) -> Option<&str> {
    source
        .lines()
        .map(str::trim)
        .take_while(|t| {
            t.is_empty() || t.starts_with("//") || t.starts_with('#') || t.starts_with(";;")
        })
        .find_map(|t| {
            let slash = t
                .strip_prefix("// osprey: flavor=")
                .or_else(|| t.strip_prefix("//osprey: flavor="))
                .map(str::trim)
                .filter(|name| *name != "python");
            let hash = t
                .strip_prefix("# osprey: flavor=")
                .or_else(|| t.strip_prefix("#osprey: flavor="))
                .map(str::trim)
                .filter(|name| *name == "python");
            let semicolon = t
                .strip_prefix(";; osprey: flavor=")
                .map(str::trim)
                .filter(|name| *name == "clojure");
            slash.or(hash).or(semicolon)
        })
}

/// The identity discipline: `check_program`, in process, no erasure.
pub const HM_DISCIPLINE: &str = "hm";

/// The value of a leading `// osprey: types=<name>` marker (`# osprey:` in
/// Python flavor). Spacing and a leading byte-order mark do not matter: a
/// marker nobody reads is a promise nobody checks.
/// Implements [TYPES-DISCIPLINE-SELECT].
#[must_use]
pub fn discipline_marker(source: &str) -> Option<&str> {
    source
        .trim_start_matches('\u{feff}')
        .lines()
        .find_map(|line| {
            let line = line.trim();
            let comment = line.strip_prefix("//").or_else(|| line.strip_prefix('#'))?;
            let directive = comment.trim_start().strip_prefix("osprey:")?;
            let value = directive.trim_start().strip_prefix("types")?;
            value.trim_start().strip_prefix('=').map(str::trim)
        })
}

/// The flavor implied by an extension: `.ospml` ⇒ ML, `.osp` ⇒ Default, `.py` ⇒ Python.
/// Any other extension yields `None` (no opinion). [FLAVOR-SELECT]
#[must_use]
pub(crate) fn flavor_from_extension(path: &str) -> Option<Flavor> {
    match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
    {
        Some("ospml") => Some(Flavor::Ml),
        Some("osp") => Some(Flavor::Default),
        Some("py") => Some(Flavor::Python),
        Some("ts") if !path.ends_with(".d.ts") => Some(Flavor::TypeScript),
        Some("dart") => Some(Flavor::Dart),
        Some("clj") => Some(Flavor::Clojure),
        _ => None,
    }
}

/// Resolve a compilation unit's flavor by precedence: explicit `flag` >
/// file marker > extension > Default. A marker and extension that disagree are a
/// hard error rather than a silent guess, so the CLI and the editor agree on the
/// same frontend for the same file. Implements [FLAVOR-SELECT]
/// (docs/specs/language/0023-LanguageFlavors.md).
///
/// # Errors
/// Returns the disagreement message when a marker and the extension select
/// different flavors, or the parse error when the marker names an unknown flavor.
pub fn resolve_flavor(flag: Option<Flavor>, path: &str, source: &str) -> Result<Flavor, String> {
    if let Some(f) = flag {
        return Ok(f);
    }
    let marker = match flavor_marker(source) {
        Some(value) => Some(value.parse::<Flavor>()?),
        None => None,
    };
    match (marker, flavor_from_extension(path)) {
        (Some(m), Some(e)) if m != e => Err(format!(
            "{path}: flavor marker (flavor={m}) and file extension (flavor={e}) disagree; \
             make them agree or pass --flavor to override"
        )),
        (Some(m), _) => Ok(m),
        (None, Some(e)) => Ok(e),
        (None, None) => Ok(Flavor::Default),
    }
}

/// Parse `source` under the flavor resolved from `path` and any file marker,
/// falling back to Default when the two disagree or name an unknown flavor (an
/// editor surfaces such conflicts as ordinary diagnostics, never a hard stop).
/// This is the entry the LSP uses so `.ospml` is read with the ML frontend.
#[must_use]
pub fn parse_program_for_path(path: &str, source: &str) -> Parsed {
    let flavor = resolve_flavor(None, path, source).unwrap_or(Flavor::Default);
    parse_program_with_flavor(source, flavor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use osprey_ast::{Expr, Stmt};

    const NUMERIC_PREFIXES: [(Flavor, &str); 2] =
        [(Flavor::Default, "let value = "), (Flavor::Ml, "value = ")];

    /// The stage-discharge errors of a Default-flavor program that must parse.
    fn discharge_errors(source: &str) -> Vec<osprey_ast::stage::StageError> {
        let parsed = parse_program_with_flavor(source, Flavor::Default);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        osprey_ast::stage::discharge(&parsed.program)
            .err()
            .unwrap_or_default()
    }

    /// [FLOAT-LITERAL-RANGE] Both flavors reject overflow at the source token.
    #[test]
    fn both_flavors_reject_overflowing_float_literals_with_positions() {
        let literal = format!("{}.0", "9".repeat(400));
        for (flavor, prefix) in NUMERIC_PREFIXES {
            for sign in ["", "-"] {
                let parsed =
                    parse_program_with_flavor(&format!("{prefix}{sign}{literal}\n"), flavor);
                assert_float_range_error(&parsed, &literal, prefix.len() + sign.len());
            }
        }
    }

    fn assert_float_range_error(parsed: &Parsed, literal: &str, column: usize) {
        assert_eq!(parsed.errors.len(), 1, "{:?}", parsed.errors);
        let error = parsed.errors.first().expect("one range diagnostic");
        assert_eq!(error.message, float_out_of_range(literal));
        assert_eq!(error.position.line, 1);
        assert_eq!(
            usize::try_from(error.position.column).expect("source column"),
            column
        );
    }

    /// [FLOAT-LITERAL-RANGE] Rejecting infinity must retain finite boundaries.
    #[test]
    fn both_flavors_accept_finite_float_boundaries_and_signed_zero() {
        for literal in [
            "0.0".to_owned(),
            "2.5".to_owned(),
            format!("{}.0", f64::MAX),
        ] {
            for (flavor, prefix) in NUMERIC_PREFIXES {
                for sign in ["", "-"] {
                    let parsed =
                        parse_program_with_flavor(&format!("{prefix}{sign}{literal}\n"), flavor);
                    assert_finite_float(&parsed, sign == "-");
                }
            }
        }
    }

    fn assert_finite_float(parsed: &Parsed, negative: bool) {
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let Some(Stmt::Let {
            value: Expr::Float(value),
            ..
        }) = parsed.program.statements.first()
        else {
            panic!("expected a float binding: {:?}", parsed.program);
        };
        assert!(value.is_finite());
        assert_eq!(value.is_sign_negative(), negative);
    }

    #[test]
    fn resolve_flavor_follows_flag_marker_extension_precedence() {
        // Flag wins outright, overriding a disagreeing extension silently.
        assert_eq!(
            resolve_flavor(Some(Flavor::Default), "a.ospml", "").expect("ok"),
            Flavor::Default
        );
        // No flag: with a neutral extension, the marker decides.
        assert_eq!(
            resolve_flavor(None, "a.txt", "// osprey: flavor=ml\nx = 1\n").expect("ok"),
            Flavor::Ml
        );
        // No flag, no marker: extension decides for both Osprey extensions.
        assert_eq!(resolve_flavor(None, "a.ospml", "").expect("ok"), Flavor::Ml);
        assert_eq!(
            resolve_flavor(None, "a.osp", "").expect("ok"),
            Flavor::Default
        );
        // Nothing at all ⇒ Default.
        assert_eq!(
            resolve_flavor(None, "a.txt", "").expect("ok"),
            Flavor::Default
        );
        // Marker and extension that disagree are a hard error, not a guess.
        assert!(resolve_flavor(None, "a.osp", "// osprey: flavor=ml\n").is_err());
        // An unknown marker name fails loudly too.
        assert!(resolve_flavor(None, "a.txt", "// osprey: flavor=fsharp\n").is_err());
    }

    /// The Default and ML spellings of one staged program, for the two surfaces
    /// added with the stage axis. Both must reach the SAME canonical AST, which
    /// is the whole content of [FLAVOR-BOUNDARY].
    const KERNEL_DEFAULT: &str = "static effect Tile { size: fn() -> int }\n\
fn shade(px) = (px * perform Tile.size()) ?: 0\n\
fn frame() = kernel\n    Tile size => 8\nin shade(2)\n";
    const KERNEL_ML: &str = "static effect Tile\n    size : Unit => int\n\nshade px = px * perform Tile.size () ?: 0\n\nframe =\n    kernel\n        Tile size => 8\n    in shade 2\n";

    /// [STAGE-GPU-KERNEL]: a `kernel` is a handler region, so it discharges by
    /// the same rewrite and leaves the same nothing behind — from either
    /// surface. Implements [STAGE-RESIDUE], [FLAVOR-BOUNDARY].
    #[test]
    fn both_flavors_discharge_a_kernel_region_to_zero_residue() {
        for (flavor, source) in [(Flavor::Default, KERNEL_DEFAULT), (Flavor::Ml, KERNEL_ML)] {
            let parsed = parse_program_with_flavor(source, flavor);
            assert!(parsed.errors.is_empty(), "{flavor:?}: {:?}", parsed.errors);
            let source_ast = format!("{:?}", parsed.program);
            assert!(source_ast.contains("Handler") && source_ast.contains("Perform"));
            let discharged = osprey_ast::stage::discharge(&parsed.program);
            assert!(discharged.is_ok(), "{flavor:?}: {discharged:?}");
            let rendered = format!("{discharged:?}");
            assert!(
                !rendered.contains("Handler"),
                "{flavor:?}: a discharged kernel must leave no handler"
            );
            assert!(
                !rendered.contains("Perform"),
                "{flavor:?}: a discharged kernel must leave no request"
            );
        }
    }

    /// [STAGE-SIGNALS-EXACT]: identity is the instantiation, and both surfaces
    /// spell the mention the same way, so a dependency set is the same set.
    #[test]
    fn both_flavors_name_a_signal_by_its_instantiation() {
        #[derive(Default)]
        struct Mentions(Vec<String>);
        impl osprey_ast::AstVisitor for Mentions {
            fn expression(&mut self, expression: &Expr) {
                if let Expr::Perform {
                    effect, operation, ..
                } = expression
                {
                    self.0.push(format!("{effect}.{operation}"));
                }
            }
        }
        let default = "static effect Signal<T> { read: fn() -> T }\n\
fn counter(n) = (perform Signal<Count>.read()) ?: n\n";
        let ml = "static effect Signal T\n    read : Unit => T\n\ncounter n = perform Signal<Count>.read () ?: n\n";
        for (flavor, source) in [(Flavor::Default, default), (Flavor::Ml, ml)] {
            let parsed = parse_program_with_flavor(source, flavor);
            assert!(parsed.errors.is_empty(), "{flavor:?}: {:?}", parsed.errors);
            let mut mentions = Mentions::default();
            osprey_ast::walk_program(&parsed.program, &mut mentions);
            assert_eq!(
                mentions.0,
                vec!["Signal<Count>.read"],
                "{flavor:?}: the dependency is the instantiation, not the bare effect"
            );
        }
    }

    /// [STAGE-GPU-LEGAL]: a kernel body that still needs a runtime handler is
    /// rejected at the boundary, naming what forced it — device code cannot
    /// leave the device to reach one.
    #[test]
    fn a_kernel_body_with_a_residual_dynamic_row_is_rejected() {
        let source = "static effect Tile { size: fn() -> int }\n\
effect Log { write: fn(string) -> Unit }\n\
fn shade(px) = {\n    perform Log.write(\"px\")\n    (px * perform Tile.size()) ?: 0\n}\n\
fn frame() = kernel\n    Tile size => 8\nin shade(2)\n";
        let errors = discharge_errors(source);
        assert!(
            errors.iter().any(|e| e.message.contains(
                "This `kernel` body performs Log.write, which can only happen at run time, not inside a kernel. Move that work outside the kernel."
            )),
            "expected the stage-legality rejection, got: {errors:?}"
        );
    }

    /// [EFFECTS-GENERIC-INSTANTIATION]: a written instantiation identifies the
    /// same operation at either stage, so an instantiated mention of a dynamic
    /// effect is a spelling of its identity, not a staging violation. Its
    /// ARITY is still the declaration's.
    #[test]
    fn an_instantiated_dynamic_effect_names_the_same_operation() {
        let source = "effect Signal<T> { read: fn() -> T }\n\
fn counter(n) = (perform Signal<Count>.read()) ?: n\n";
        let errors = discharge_errors(source);
        assert!(errors.is_empty(), "{errors:?}");
        let errors = discharge_errors(
            "effect Signal<T> { read: fn() -> T }\n\
fn counter(n) = (perform Signal<Count, Extra>.read()) ?: n\n",
        );
        assert!(
            !errors.is_empty(),
            "a two-argument mention of a one-parameter effect must be rejected"
        );
    }

    #[test]
    fn parse_program_for_path_selects_ml_for_ospml() {
        // The `.ospml` extension routes through the ML frontend, so a layout,
        // curry-by-default source parses cleanly where the Default frontend would
        // reject the bare `:` signature and `\` lambda.
        let ml = parse_program_for_path("tour.ospml", "inc : int -> int\ninc x = x + 1\n");
        assert!(ml.errors.is_empty(), "ml errors: {:?}", ml.errors);
        assert_eq!(ml.flavor, Flavor::Ml);
        // A `.osp` path stays on the Default frontend.
        let def = parse_program_for_path("m.osp", "fn inc(x: int) -> int = x + 1\n");
        assert!(def.errors.is_empty(), "default errors: {:?}", def.errors);
        assert_eq!(def.flavor, Flavor::Default);
    }
}
