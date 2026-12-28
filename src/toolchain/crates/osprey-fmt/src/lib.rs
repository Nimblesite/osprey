//! The Osprey source formatter.
//!
//! One entry point, [`format_source`], formats a whole file in the flavor it is
//! told. The two flavors lay code out very differently — the Default flavor is
//! C-style and brace-driven ([`brace`]); the ML flavor is indentation-significant
//! ([`layout`]) — but both share the flavor-neutral line [`scan`]ner and obey the
//! same two guarantees:
//!
//! * **Meaning-preserving.** After reformatting, the candidate text is reparsed
//!   and its AST is compared to the original's. If they differ in any way (or the
//!   candidate fails to parse), the file is left unchanged and the rejection is
//!   **reported** — it is the formatter's own defect, so it is never swallowed
//!   into a result indistinguishable from "already formatted". ML input also has
//!   one constrained recovery for an accidentally dedented suffix: it is accepted
//!   only when indenting from a reported error restores a complete parse.
//! * **Idempotent.** Formatting already-formatted text is a no-op.
//!
//! The same function backs both the `osprey fmt` CLI command and the language
//! server's `textDocument/formatting` request, so an editor and the command line
//! always agree.

mod brace;
mod layout;
mod python;
mod scan;

pub use osprey_syntax::Flavor;

/// Columns per indentation level. Both flavors render one nesting level as this
/// many spaces.
const INDENT_WIDTH: usize = 4;

/// Format `src` in the given [`Flavor`].
///
/// # Errors
/// Returns the source's syntax errors (as `line:col: message` strings) when the
/// input does not parse, except for a recoverable dedented ML suffix or an ML
/// line indented one level too deep; or
/// [`DECLINED`] when the formatter's own output fails the meaning-preservation
/// guard in [`accept`].
pub fn format_source(src: &str, flavor: Flavor) -> Result<String, Vec<String>> {
    let mut source = src.to_owned();
    let mut parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    if !parsed.errors.is_empty()
        && flavor == Flavor::Ml
        && let Some(repaired) = layout::repair_dedented_suffix(&source, &parsed.errors)
            .or_else(|| layout::repair_deeper_line(&source, &parsed.errors))
    {
        source = repaired;
        parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    }
    if !parsed.errors.is_empty() {
        return Err(parsed.errors.iter().map(error_line).collect());
    }
    let candidate = match flavor {
        Flavor::Default => brace::format(&source),
        Flavor::Ml => layout::format(&source),
        Flavor::Python => python::format(&source),
        // The file's own TypeScript formatter owns its layout.
        Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => source.clone(),
    };
    accept(&parsed.program, candidate, flavor)
}

/// Format `src` using the flavor resolved from `path` (its extension and any
/// in-source flavor marker), the same precedence the compiler uses.
///
/// # Errors
/// Returns a single-element error list when the flavor cannot be resolved (a
/// marker/extension conflict), otherwise the errors from [`format_source`].
pub fn format_for_path(path: &str, src: &str) -> Result<String, Vec<String>> {
    // A source checked by another discipline is that checker's syntax, which
    // the ordinary parser does not read: its checker owns its layout
    // ([TYPES-DISCIPLINE-SEAM]).
    let disciplined = osprey_syntax::discipline_marker(src)
        .is_some_and(|name| name != osprey_syntax::HM_DISCIPLINE);
    match osprey_syntax::resolve_flavor(None, path, src) {
        Ok(_) if disciplined => Ok(src.to_owned()),
        Ok(flavor) => format_source(src, flavor),
        Err(message) => Err(vec![message]),
    }
}

/// Reported when the reparse guard rejects the formatter's own output.
///
/// The wording says whose fault it is, because it is never the author's: the
/// input parsed cleanly a moment earlier.
pub const DECLINED: &str =
    "formatter declined: its own output does not reparse to the same program (formatter defect); \
     the file is left unchanged";

/// The guard that makes formatting meaning-preserving: `candidate` is returned
/// only when it reparses to exactly the same program as the original.
///
/// A rejection is **reported**, not swallowed. Returning the input verbatim
/// instead — as this did until plan 0019 closed it — is indistinguishable from
/// "this file was already formatted", so a formatter that had stopped
/// formatting a whole class of file would sail through the corpus audit and
/// through `osprey fmt --check` alike.
///
/// # Errors
/// Returns [`DECLINED`], followed by the candidate's own syntax errors when it
/// no longer parses at all.
fn accept(
    original: &osprey_ast::Program,
    candidate: String,
    flavor: Flavor,
) -> Result<String, Vec<String>> {
    let reparsed = osprey_syntax::parse_program_with_flavor(&candidate, flavor);
    if !reparsed.errors.is_empty() {
        return Err(std::iter::once(DECLINED.to_owned())
            .chain(reparsed.errors.iter().map(error_line))
            .collect());
    }
    // Compared without source coordinates: moving a node to a new line is the
    // whole point of formatting, so a position difference is the one difference
    // that must not count ([`osprey_ast::canonical`]).
    if osprey_ast::canonical::without_positions(&reparsed.program)
        == osprey_ast::canonical::without_positions(original)
    {
        return Ok(candidate);
    }
    Err(vec![DECLINED.to_owned()])
}

/// Render a syntax error as `line:col: message`.
fn error_line(err: &osprey_syntax::SyntaxError) -> String {
    format!(
        "{}:{}: {}",
        err.position.line, err.position.column, err.message
    )
}

/// The leading whitespace for a given nesting depth.
pub(crate) fn indent_to(depth: i32) -> String {
    let levels = usize::try_from(depth.max(0)).unwrap_or(0);
    " ".repeat(levels * INDENT_WIDTH)
}

/// Join formatted lines into final output: collapse runs of blank lines to a
/// single separator, drop leading and trailing blanks, and end with exactly one
/// newline. Empty input yields an empty string.
pub(crate) fn finalize(lines: &[String]) -> String {
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    let mut pending_blank = false;
    for line in lines {
        if line.is_empty() {
            pending_blank = true;
            continue;
        }
        if pending_blank && !out.is_empty() {
            out.push("");
        }
        pending_blank = false;
        out.push(line);
    }
    if out.is_empty() {
        return String::new();
    }
    let mut joined = out.join("\n");
    joined.push('\n');
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_flavor_reindents_and_round_trips() {
        let src = "fn main() = {\nprint(1)\n}\n";
        let out = format_source(src, Flavor::Default).expect("formats");
        assert_eq!(out, "fn main() = {\n    print(1)\n}\n");
        // Idempotent.
        assert_eq!(
            format_source(&out, Flavor::Default).expect("re-formats"),
            out
        );
    }

    #[test]
    fn explicit_empty_effect_rows_survive_formatting_in_both_flavors() {
        for (source, flavor) in [
            ("fn f() -> int ![] = 42\n", Flavor::Default),
            ("f : Unit -> int ![]\nf () = 42\n", Flavor::Ml),
        ] {
            let formatted = format_source(source, flavor).expect("format empty row");
            assert!(formatted.contains("![]"), "{flavor:?}: {formatted}");
            assert_eq!(
                format_source(&formatted, flavor).expect("reformat empty row"),
                formatted,
                "{flavor:?}"
            );
        }
    }

    #[test]
    fn open_effect_rows_survive_formatting_in_both_flavors() {
        for (source, flavor) in [
            (
                "fn invoke(callback: fn() -> Unit) -> Unit ![Log | e] = callback()\n",
                Flavor::Default,
            ),
            (
                "invoke : (Unit -> Unit) -> Unit ![Log | e]\ninvoke callback = callback ()\n",
                Flavor::Ml,
            ),
        ] {
            let formatted = format_source(source, flavor).expect("format open row");
            assert!(formatted.contains("Log"), "{flavor:?}: {formatted}");
            assert!(formatted.contains("| e"), "{flavor:?}: {formatted}");
            assert_eq!(
                format_source(&formatted, flavor).expect("reformat open row"),
                formatted,
                "{flavor:?}"
            );
        }
    }

    #[test]
    fn inner_doc_comments_survive_formatting_in_both_flavors() {
        // The formatter's guarantee is meaning-preservation, and since `//!`
        // lowers to `Program::doc` / `Stmt::Namespace::inner_doc` /
        // `Stmt::Module::inner_doc`, the reparse-and-compare check now guards
        // inner documentation the same way it guards code: a formatter that
        // dropped or reattached a `//!` would change the AST and be rejected.
        // Implements [DOC-SIGIL-INNER].
        let default_src = concat!(
            "//! The whole file.\n",
            "//! Second line.\n",
            "\n",
            "/// Outer.\n",
            "module M {\n",
            "    //! From inside.\n",
            "    export let x = 1\n",
            "}\n",
        );
        let out = format_source(default_src, Flavor::Default).expect("formats");
        assert_eq!(out, default_src, "Default `//!` must survive verbatim");
        assert_eq!(
            format_source(&out, Flavor::Default).expect("re-formats"),
            out,
            "and formatting must stay idempotent"
        );

        let ml_src = concat!(
            "//! The whole file.\n",
            "\n",
            "(** Outer. *)\n",
            "module M\n",
            "    //! From inside.\n",
            "    export x = 1\n",
        );
        let ml_out = format_source(ml_src, Flavor::Ml).expect("formats");
        assert_eq!(ml_out, ml_src, "ML `//!` must survive verbatim");
        assert_eq!(
            format_source(&ml_out, Flavor::Ml).expect("re-formats"),
            ml_out
        );
    }

    #[test]
    fn ml_flavor_regrids_layout() {
        let src = "main () =\n  print 1\n";
        let out = format_source(src, Flavor::Ml).expect("formats");
        assert_eq!(out, "main () =\n    print 1\n");
    }

    #[test]
    fn ml_format_keeps_nested_rest_of_block_handlers() {
        // A handler governs the rest of its block, and a block may open
        // another handler inside a binding: the formatter reproduces that
        // nesting exactly, one indentation level per block, so a re-format is
        // a fixed point. [EFFECTS-HANDLE-REST]
        let src = concat!(
            "bridge () =\n",
            "    result =\n",
            "        handle Log\n",
            "            line message =>\n",
            "                transcript := message\n",
            "        answer =\n",
            "            handle Prompt\n",
            "                ask field =>\n",
            "                    answer := field\n",
            "            form ()\n",
            "        answer\n",
            "    legacyTranscript = transcript\n",
        );

        assert_eq!(format_source(src, Flavor::Ml), Ok(src.to_owned()));
    }

    #[test]
    fn unparseable_source_is_reported_not_mangled() {
        let result = format_source("fn main( = {\n", Flavor::Default);
        assert!(result.is_err(), "{result:?}");
    }

    /// A candidate that reparses cleanly but to a *different* program is the
    /// dangerous shape: nothing downstream would notice. Reached directly,
    /// because the real formatter is not supposed to be able to produce it.
    #[test]
    fn a_candidate_that_changes_meaning_is_reported_not_returned_as_the_input() {
        let original = osprey_syntax::parse_program("let a = 1\n").program;
        let result = accept(&original, "let a = 2\n".to_owned(), Flavor::Default);
        assert_eq!(result, Err(vec![DECLINED.to_owned()]));
    }

    /// A candidate that no longer parses carries its own errors after the
    /// verdict, so the formatter defect can be located.
    #[test]
    fn an_unparseable_candidate_reports_the_verdict_and_its_errors() {
        let original = osprey_syntax::parse_program("let a = 1\n").program;
        let result = accept(&original, "let a = {\n".to_owned(), Flavor::Default);
        match result {
            Err(errors) => {
                assert_eq!(errors.first().map(String::as_str), Some(DECLINED));
                assert!(errors.len() > 1, "no candidate errors: {errors:?}");
            }
            Ok(text) => assert_eq!(text, DECLINED, "declined candidate accepted"),
        }
    }

    /// The accepting direction, so the two tests above cannot pass by the guard
    /// having been wired to reject everything.
    #[test]
    fn an_equivalent_candidate_is_returned_verbatim() {
        let original = osprey_syntax::parse_program("let a = 1\n").program;
        let candidate = "let  a  =  1\n".to_owned();
        assert_eq!(
            accept(&original, candidate.clone(), Flavor::Default),
            Ok(candidate)
        );
    }

    #[test]
    fn path_resolves_flavor_from_extension() {
        assert!(format_for_path("a.ospml", "main () =\n    print 1\n").is_ok());
        assert!(format_for_path("a.osp", "fn main() = {\n    print(1)\n}\n").is_ok());
    }

    #[test]
    fn finalize_collapses_blanks_and_trims_edges() {
        let lines = vec![
            String::new(),
            "a".to_owned(),
            String::new(),
            String::new(),
            "b".to_owned(),
            String::new(),
        ];
        assert_eq!(finalize(&lines), "a\n\nb\n");
    }

    #[test]
    fn finalize_of_nothing_is_empty() {
        assert_eq!(finalize(&[]), "");
        assert_eq!(finalize(&[String::new(), String::new()]), "");
    }

    #[test]
    fn indent_steps_in_four_space_units() {
        assert_eq!(indent_to(0), "");
        assert_eq!(indent_to(2), "        ");
        assert_eq!(indent_to(-3), "");
    }

    #[test]
    fn default_modules_preserve_file_namespace_paths_and_signature_blocks() {
        // [MODULES-FILE-SCOPED-NAMESPACE] Formatting changes indentation only;
        // the semicolon namespace and `::` qualification survive verbatim.
        let src = concat!(
            "namespace \"com.example/reports\";\n",
            "signature TaxApi {\n",
            "    fn rate() -> int\n",
            "}\n",
            "module Tax : TaxApi {\n",
            "    export fn rate() -> int = 10\n",
            "}\n",
            "import \"com.example/reports\" as reports\n",
            "let gross = reports::Tax::rate()\n",
        );
        let once = format_source(src, Flavor::Default).expect("formats modules");
        assert_eq!(once, src, "canonical module source is preserved");
        assert!(
            once.starts_with("namespace \"com.example/reports\";\n"),
            "{once}"
        );
        assert!(once.contains("    fn rate() -> int\n"), "{once}");
        assert!(once.contains("reports::Tax::rate()"), "{once}");
        assert_eq!(
            format_source(&once, Flavor::Default).expect("idempotent"),
            once
        );
    }

    #[test]
    fn ml_layout_import_members_and_modules_are_preserved_idempotently() {
        // [MODULES-IMPORT] The creamy ML surface keeps layout member imports;
        // `::` remains qualification and no Default braces/semicolons appear.
        let src = concat!(
            "namespace billing\n",
            "import billing::Tax\n",
            "    addTax\n",
            "    zero as noTax\n",
            "module Invoice\n",
            "    export total = addTax 100\n",
        );
        let once = format_source(src, Flavor::Ml).expect("formats ML modules");
        assert_eq!(once, src, "canonical ML module source is preserved");
        assert!(once.contains("import billing::Tax\n"), "{once}");
        assert!(once.contains("    addTax\n    zero as noTax\n"), "{once}");
        assert!(once.contains("module Invoice\n    export total"), "{once}");
        assert!(!once.contains('{') && !once.contains(';'), "{once}");
        assert_eq!(format_source(&once, Flavor::Ml).expect("idempotent"), once);
    }

    #[test]
    fn ml_field_update_survives_line_and_column_shifts() {
        // [FLAVOR-ML-RECORD-UPDATE-FIELD] Synthetic binders for `recv.field(f = v)`
        // must not embed source line or column numbers, or collapsing blank lines
        // or reindenting changes the lowered AST and makes `accept` decline.
        let src = concat!(
            "type Inner =\n",
            "    value : int\n",
            "type Outer =\n",
            "    inner : Inner\n",
            "\n",
            "\n",
            "bump outer =\n",
            "  outer.inner(value = 2)\n",
        );
        let once = format_source(src, Flavor::Ml).expect("formats field update");
        assert!(once.contains("    outer.inner(value = 2)\n"), "{once}");
        assert!(!once.contains("\n\n\n"), "{once}");
        assert_eq!(format_source(&once, Flavor::Ml).expect("idempotent"), once);
    }
}
