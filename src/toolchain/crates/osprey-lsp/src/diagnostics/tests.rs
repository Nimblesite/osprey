use super::*;
const U16: PositionEncoding = PositionEncoding::Utf16;

const OSP: &str = "file:///a.osp";

#[test]
fn a_discarded_result_statement_is_an_error_in_each_flavor() {
    for (uri, source, line) in [
        (OSP, "fn main() = {\n    parseInt(\"bad\")\n    print(\"ok\")\n}\n", 1),
        ("file:///a.ospml", "main () =\n    parseInt \"bad\"\n    print \"ok\"\n", 1),
        ("file:///a.py", "# osprey: flavor=python\ndef main() -> None:\n    parseInt(\"bad\")\n    print(\"ok\")\n", 2),
        ("file:///a.ts", "// osprey: flavor=typescript\nfunction main() {\n    parseInt(\"bad\");\n    print(\"ok\");\n}\n", 2),
    ] {
        let diagnostics = compute(source, uri, U16);
        let [error] = diagnostics.as_slice() else {
            panic!("{uri}: expected one discarded-Result error: {diagnostics:?}");
        };
        assert_eq!(error.severity, Severity::Error, "{uri}");
        assert_eq!(error.code.as_deref(), Some("type-error"), "{uri}");
        assert_eq!(error.range.0, line, "{uri}");
        assert!(error.message.starts_with("This `Result` is thrown away"), "{uri}: {}", error.message);
    }
}

/// The editor refuses what `osprey --check` refuses: a header naming a type
/// discipline in a file no project gives a checker. (#781)
#[test]
fn a_lone_file_never_ignores_its_type_discipline() {
    for (uri, header, body) in [
        (OSP, "// osprey: types=", "fn half(p) = p\n"),
        ("file:///a.ospml", "// osprey: types=", "half p = p\n"),
        (
            "file:///a.py",
            "# osprey: flavor=python\n# osprey: types=",
            "def half(p: int) -> int:\n    return p\n",
        ),
        (
            "file:///a.ts",
            "// osprey: flavor=typescript\n// osprey: types=",
            "export function half(p: number): number {\n  return p;\n}\n",
        ),
        (
            "file:///a.dart",
            "// osprey: types=",
            "int half(int p) {\n  return p;\n}\n",
        ),
    ] {
        let line = u32::try_from(header.lines().count() - 1).expect("short header");
        for discipline in ["bounded", "nosuch"] {
            let source = format!("{header}{discipline}\n{body}");
            let errors: Vec<_> = compute(&source, uri, U16)
                .into_iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            let [error] = errors.as_slice() else {
                panic!("{uri}: expected one unchecked-discipline error: {errors:?}");
            };
            assert_eq!(error.range.0, line, "{uri}");
            let expected = format!("Nothing checks the `{discipline}` guarantees in this file, because it is not part of a project.");
            assert!(
                error.message.starts_with(&expected),
                "{uri}: {}",
                error.message
            );
        }
        // No header at all, and a contract line above the body (#828).
        let opener = if header.starts_with('#') { "#" } else { "//" };
        let flavor = header
            .replace("// osprey: types=", "")
            .replace("# osprey: types=", "");
        let unread = compute(
            &format!("{flavor}{opener} @requires p > 0\n{body}"),
            uri,
            U16,
        );
        let refused: Vec<_> = unread
            .iter()
            .filter(|d| {
                d.message
                    .starts_with("Nothing checks the contract line in this module")
            })
            .collect();
        assert_eq!(refused.len(), 1, "{uri}: {unread:?}");
        assert!(
            refused
                .iter()
                .all(|d| d.severity == Severity::Error && d.range.0 == line),
            "{uri}: {refused:?}"
        );
        let errors = unread.iter().filter(|d| d.severity == Severity::Error);
        assert_eq!(errors.count(), 1, "{uri}: {unread:?}");
        let checked = compute(&format!("{header}hm\n{body}"), uri, U16);
        assert!(
            checked.iter().all(|d| d.severity != Severity::Error),
            "{uri}: {checked:?}"
        );
    }
}

/// A `.dart` file under `pubspec.yaml` with a BOM or loose spacing in its
/// `// osprey:` directive is not stock Dart and still gets checked (#845).
#[test]
fn stock_dart_respects_bom_and_loose_osprey_headers() {
    let root = std::env::temp_dir().join(format!("osprey-stock-dart-{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib")).expect("create fixture");
    std::fs::write(root.join("pubspec.yaml"), "name: sample\n").expect("write pubspec");
    let dart = root.join("lib/widget.dart");
    let uri = lspkit_server::uri::path_to_uri(&dart).expect("uri");
    for header in [
        "\u{feff}// osprey: types=bounded\n",
        "//osprey: types=bounded\n",
        "//  osprey:  types = bounded\n",
    ] {
        let source = format!("{header}int half(int p) {{ return p; }}\n");
        let errors: Vec<_> = compute(&source, &uri, U16)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(
            errors.iter().any(|d| d
                .message
                .contains("Nothing checks the `bounded` guarantees")),
            "{header:?}: {errors:?}"
        );
    }
    let plain = compute("int half(int p) { return p; }\n", &uri, U16);
    assert!(plain.is_empty(), "stock Dart stays quiet: {plain:?}");
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn file_scope_result_warning_marks_the_binding_name() {
    for (uri, source, line, column) in [
        (
            OSP,
            "let dropped = parseInt(\"bad\")\nprint(\"ok\")\n",
            0,
            4,
        ),
        (
            "file:///a.ospml",
            "dropped = parseInt \"bad\"\nprint \"ok\"\n",
            0,
            0,
        ),
        (
            "file:///a.py",
            "# osprey: flavor=python\ndropped = parseInt(\"bad\")\nprint(\"ok\")\n",
            1,
            0,
        ),
        (
            "file:///a.ts",
            "// osprey: flavor=typescript\nconst dropped = parseInt(\"bad\");\nprint(\"ok\");\n",
            1,
            6,
        ),
    ] {
        let diagnostics = compute(source, uri, U16);
        let [warning] = diagnostics.as_slice() else {
            panic!("{uri}: expected one unused Result warning: {diagnostics:?}");
        };
        assert_eq!(warning.code.as_deref(), Some("unused-result"), "{uri}");
        assert_eq!(warning.range, (line, column, line, column + 7), "{uri}");
        assert_eq!(warning.severity, Severity::Warning, "{uri}");
    }
}

#[test]
fn unused_private_module_binding_warns_at_the_cli_span() {
    // Starts where the CLI reports `2:4` and, like every warning, runs to the end of the line.
    for (uri, source, end) in [
        (OSP, "module Inner {\n    let hidden = 5\n    export fn shown() -> int = 1\n}\n\nfn main() = print(Inner::shown())\n", 18),
        ("file:///a.ospml", "module Inner\n    hidden = 5\n    export shown () = 1\n\nmain () = print (Inner::shown ())\n", 14),
    ] {
        let diagnostics = compute(source, uri, U16);
        let warning = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code.as_deref() == Some("unused-private"))
            .unwrap_or_else(|| panic!("{uri}: private module binding should warn: {diagnostics:?}"));
        assert_eq!(warning.range, (1, 4, 1, end), "{uri}");
        assert_eq!(warning.severity, Severity::Warning, "{uri}");
        assert!(warning.message.contains("The private value `Inner::hidden` is never used. Delete it."), "{uri}: {}", warning.message);
        assert_eq!(diagnostics.len(), 1, "{uri}: {diagnostics:?}");
    }
}

#[test]
fn inferred_program_is_clean_and_redundant_return_is_a_warning() {
    assert!(compute("fn main() = print(\"hi\")\n", OSP, U16).is_empty());
    let diags = compute("fn main() -> Unit = print(\"hi\")\n", OSP, U16);
    assert_redundant_annotations(
        &diags,
        &[(
            "The return type `Unit` on `main` is not needed because Osprey already infers it. Remove it.",
            (0, 10, 0, 17),
        )],
    );
}

#[test]
fn ml_flavor_file_is_parsed_by_its_own_frontend() {
    // The exact editor regression: a layout, curry-by-default `.ospml` source
    // (bare `:` signature, `\` lambda, whitespace application) must parse
    // cleanly under the ML frontend rather than be flagged as broken Default
    // syntax. Selecting the flavor by the document path is what fixes it.
    let ml = "inc : int -> int\ninc x = wrapAdd x 1\nmain () =\n    print \"v=${toString (inc 41)}\"\n    0\n";
    let diagnostics = compute(ml, "file:///tour.ospml", U16);
    assert_redundant_annotations(
        &diagnostics,
        &[(
            "The type signature on `inc` is not needed because Osprey already infers `(int) -> int`. Remove it.",
            (0, 0, 0, 16),
        )],
    );
    // The same source under a `.osp` path is genuinely not Default syntax, so
    // the Default frontend still reports errors — proving the path drives the
    // flavor rather than the diagnostics silently accepting everything.
    let as_default = compute(ml, OSP, U16);
    assert!(
        !as_default.is_empty(),
        "ML source is not valid Default syntax"
    );
    assert!(
        as_default.iter().all(|diagnostic| {
            diagnostic.severity == Severity::Error
                && diagnostic.code.as_deref() == Some("syntax-error")
        }),
        "{as_default:?}"
    );
}

#[test]
fn a_flavor_marker_that_fights_the_extension_is_reported_not_guessed() {
    // [FLAVOR-SELECT] makes a marker/extension disagreement a HARD error so
    // the editor and the CLI never read one file two ways. The CLI refuses
    // to build it; the editor used to fall back to Default and show the
    // file as green, so a `.ospml` mislabelled `flavor=default` looked fine
    // right up until the build failed. Report it instead of guessing.
    let src = "// osprey: flavor=default\ninc x = x + 1\n";
    let diags = compute(src, "file:///tour.ospml", U16);
    let first = diags.first().expect("the disagreement must be reported");
    assert_eq!(first.code.as_deref(), Some("flavor-error"), "{diags:?}");
    assert!(first.message.contains("disagree"), "{}", first.message);
    // The conflict is the ONLY finding: parsing under a guessed flavor
    // would bury it under a cascade of phantom syntax errors.
    assert_eq!(diags.len(), 1, "{diags:?}");
    // An agreeing marker stays silent and still selects the ML frontend.
    let agree = "// osprey: flavor=ml\ninc x = x + 1\n";
    assert!(compute(agree, "file:///tour.ospml", U16).is_empty());
}

// ---------- [TESTING-SKIP-WARNING] ----------

/// The one `test-skipped` finding `diags` holds, at `severity`, on line 2 and
/// whose message carries `needle`; `label` names it when it is missing.
fn skip_finding<'a>(
    diags: &'a [Diagnostic],
    severity: Severity,
    needle: &str,
    label: &str,
) -> &'a Diagnostic {
    assert_eq!(diags.len(), 1, "{diags:?}");
    let found = diags.first().expect(label);
    assert_eq!(found.severity, severity);
    assert_eq!(found.code.as_deref(), Some("test-skipped"));
    assert_eq!(found.range.0, 2, "{label} sits on the test call's line");
    assert!(found.message.contains(needle), "{}", found.message);
    found
}

#[test]
fn a_statically_skipped_test_raises_a_warning_diagnostic() {
    // A skipped test is never silent: the `Skip` verdict at the body's
    // result position warns on the `test` call's own line, in both flavors.
    let src = "type Verdict = Pass | Fail(string) | Skip(string)\n\n\
               test(\"ignored case\", fn() => Skip(\"blocked on #123\"))\n\
               test(\"live case\", fn() => expect(1, 1))\n";
    let diags = compute(src, OSP, U16);
    let warn = skip_finding(
        &diags,
        Severity::Warning,
        "test 'ignored case' is skipped: blocked on #123",
        "warning",
    );
    assert_eq!(warn.source.as_deref(), Some("osprey"));

    let ml = "type Verdict = Pass | Fail string | Skip string\n\n\
              test \"ml ignored\" (\\() => Skip \"later\")\n";
    let diags = compute(ml, "file:///skip.ospml", U16);
    assert_eq!(diags.len(), 1, "{diags:?}");
    let warn = diags.first().expect("ML warning");
    assert_eq!(warn.severity, Severity::Warning);
    assert!(
        warn.message.contains("test 'ml ignored' is skipped: later"),
        "{}",
        warn.message
    );
}

#[test]
fn a_skip_with_no_reason_is_an_error_not_a_warning() {
    // [TESTING-SKIP-REASON] a reasoned skip is a debt someone can weigh, so
    // it warns; a skip that refuses to say why is a defect, so it errors.
    // Every reasonless spelling is caught: `Skip("")`, and the bare `Skip`
    // of a `Verdict` whose skip state declares no payload.
    let src = "type Verdict = Pass | Fail(string) | Skip(string)\n\n\
               test(\"unexplained\", fn() => Skip(\"\"))\n";
    let diags = compute(src, OSP, U16);
    let _ = skip_finding(
        &diags,
        Severity::Error,
        "test 'unexplained' is skipped with no reason",
        "error",
    );

    let bare = "type Verdict = Pass | Fail | Skip\n\n\
                test(\"bare skip\", fn() => Skip)\n";
    let diags = compute(bare, OSP, U16);
    assert!(
        diags
            .iter()
            .any(|d| d.severity == Severity::Error && d.code.as_deref() == Some("test-skipped")),
        "{diags:?}"
    );
}

#[test]
fn skip_warnings_ride_alongside_type_errors() {
    // The warning must not vanish because the file has other findings.
    let src = "type Verdict = Pass | Fail(string) | Skip(string)\n\
               fn broken() -> int = nope(1)\n\
               test(\"parked\", fn() => Skip(\"awaiting fix\"))\n";
    let diags = compute(src, OSP, U16);
    assert!(
        diags.iter().any(|d| d.severity == Severity::Error),
        "{diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.severity == Severity::Warning && d.code.as_deref() == Some("test-skipped")),
        "{diags:?}"
    );
}

#[test]
fn a_dynamically_guarded_test_does_not_warn_statically() {
    // `assume`-style skips are runtime outcomes; only a body that
    // LITERALLY results in `Skip` is statically an ignored test.
    let src = "type Verdict = Pass | Fail(string) | Skip(string)\n\
               fn guard(n) = match n > 1 { true => Pass false => Skip(\"small\") }\n\
               test(\"guarded\", fn() => guard(2))\n";
    let diags = compute(src, OSP, U16);
    assert!(
        diags
            .iter()
            .all(|d| d.code.as_deref() != Some("test-skipped")),
        "{diags:?}"
    );
}

#[test]
fn syntax_error_is_reported_with_source_and_code() {
    let diags = compute("fn main( = 1\n", OSP, U16);
    assert!(!diags.is_empty());
    let first = diags.first().expect("diagnostic");
    assert_eq!(first.severity, Severity::Error);
    assert_eq!(first.source.as_deref(), Some("osprey"));
    assert_eq!(first.code.as_deref(), Some("syntax-error"));
}

#[test]
fn type_error_surfaces_when_parse_is_clean() {
    // Referencing an unknown function type-checks but does not parse-fail.
    let diags = compute("fn main() -> int = nope(1)\n", OSP, U16);
    assert!(!diags.is_empty(), "an unknown call type-errors");
    assert!(
        diags
            .iter()
            .all(|d| d.code.as_deref() == Some("type-error")),
        "{diags:?}"
    );
    // Every diagnostic carries the osprey source, is an error, and spans a
    // non-empty range on its line.
    for d in &diags {
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.source.as_deref(), Some("osprey"));
        let (sl, sc, el, ec) = d.range;
        assert_eq!(sl, el, "single-line span: {d:?}");
        assert!(ec > sc, "non-empty span: {d:?}");
        assert_ne!(d.message, "");
    }
}

#[test]
fn diagnostic_columns_are_remeasured_in_the_selected_encoding() {
    // [LSP-DIAGNOSTICS], [LSP-ENCODING]
    // A multi-byte identifier shifts the byte column; the wire range must be
    // re-measured so the same program reports a wider start under UTF-8 than
    // under UTF-16 when the error sits past a multi-byte char.
    let src = "fn café() -> int = nope(1)\n";
    let u16 = compute(src, OSP, PositionEncoding::Utf16);
    let u8 = compute(src, OSP, PositionEncoding::Utf8);
    // Both encodings find at least one diagnostic on the first line.
    assert!(!u16.is_empty() && !u8.is_empty(), "{u16:?} {u8:?}");
    assert!(u16.iter().all(|d| d.range.0 == 0));
    assert!(u8.iter().all(|d| d.range.0 == 0));
}

#[test]
fn a_typescript_flavor_document_gets_osprey_diagnostics_in_utf16() {
    // [FLAVOR-TS-VERIFICATION], [LSP-ENCODING]: a `.ts` document the editor
    // opted in is parsed by the TypeScript-flavor frontend. Its byte column is
    // re-measured in UTF-16: the emoji before `var` is four bytes and two code
    // units, so `var` is at UTF-16 column 16, not byte column 18.
    let source = "const s = \"😀\"; var y = 2;\n";
    let diagnostics = compute(source, "file:///api.ts", U16);
    let found = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.message.contains("`var`"))
        .unwrap_or_else(|| panic!("{diagnostics:?}"));
    assert_eq!(found.code.as_deref(), Some("syntax-error"));
    assert_eq!((found.range.0, found.range.1), (0, 16), "{found:?}");
    // A clean TypeScript-flavor program has no findings.
    let clean = compute(
        "function main() {\n  console.log(\"hi\");\n}\n",
        "file:///api.ts",
        U16,
    );
    assert!(clean.is_empty(), "{clean:?}");
}

/// [FLAVOR-PYTHON-CST] A missing f-string expression has an empty byte span
/// immediately after its opening brace, after a surrogate pair and an accent.
#[test]
fn python_recovery_uses_the_negotiated_encoding() {
    let source = "# osprey: flavor=python\r\ndef café():\r\n    return f\"😀é{}\"\r\n";
    for (encoding, column) in [(U16, 17), (PositionEncoding::Utf8, 20)] {
        let diagnostics = compute(source, "file:///ranges.py", encoding);
        let missing = diagnostics.iter().find(|d| {
            d.message == "A name is missing here. Add it, or check the code just before it."
        });
        assert_eq!(
            missing.map(|d| (d.range.0, d.range.1)),
            Some((2, column)),
            "{diagnostics:?}"
        );
    }
}

/// A finding reported past the source's last line (an unterminated program's end of file) keeps
/// its byte column and a one-unit span in every encoding, rather than measuring a missing line.
#[test]
fn a_finding_past_the_last_line_keeps_its_column() {
    let source = "fn main() = print(\"é\")\n";
    for encoding in [U16, PositionEncoding::Utf8] {
        for (line, column) in [(2, 0), (2, 7), (9, 3)] {
            let found = warning(
                source,
                Position { line, column },
                "past the end",
                "test-code",
                encoding,
            );
            assert_eq!(
                found.range,
                (line - 1, column, line - 1, column + 1),
                "{found:?}"
            );
            assert_eq!(found.code.as_deref(), Some("test-code"));
            assert_eq!(found.message, "past the end");
        }
        let inside = warning(
            source,
            Position {
                line: 1,
                column: 12,
            },
            "inside",
            "test-code",
            encoding,
        );
        assert_eq!((inside.range.0, inside.range.1), (0, 12), "{inside:?}");
        assert!(inside.range.3 > inside.range.1, "{inside:?}");
    }
}

/// #530: Default-flavor `if` / `else if` / `else` branches with `let`
/// declarations diagnose cleanly when valid and report errors inside branches.
#[test]
fn default_if_branch_declarations_diagnose_cleanly() {
    let valid = concat!(
        "fn pick(n) = if n > 0 {\n",
        "    let doubled = wrapMul(n, 2)\n",
        "    doubled\n",
        "} else if n == 0 {\n",
        "    let zero = 0\n",
        "    zero\n",
        "} else {\n",
        "    let neg = -1\n",
        "    neg\n",
        "}\n",
        "print(\"${toString(pick(3))}\")\n",
    );
    let ok = compute(valid, "file:///if_decl_ok.osp", U16);
    assert!(
        ok.is_empty(),
        "valid if-branch lets had diagnostics: {ok:?}"
    );

    let unused = concat!(
        "fn pick(n) = if n > 0 {\n",
        "    let dead = 1\n",
        "    n\n",
        "} else {\n",
        "    0\n",
        "}\n",
        "print(\"${toString(pick(3))}\")\n",
    );
    let diags = compute(unused, "file:///if_decl_unused.osp", U16);
    assert!(
        diags
            .iter()
            .any(|d| d.range.0 == 1 && d.message.contains("dead")),
        "expected unused-variable diagnostic at line 2 for `dead`: {diags:?}"
    );
}

/// #496: ML `match` arms dropped by layout inside `${…}` report the real cause
/// at the `match` keyword's exact line and column, never a false "has no arms".
#[test]
fn ml_match_inside_interpolation_reports_located_cause() {
    let source = "a = 1\nprint \"${mapList ([1, 2], \\x => match x\n    1 => \"one\"\n    _ => \"other\")}\"\n";
    let diags = compute(source, "file:///interp_match.ospml", U16);
    assert!(
        diags.iter().any(|d| {
            d.range.0 == 1
                && d.range.1 == 32
                && d.message.contains("arms of this `match` inside `${…}`")
        }),
        "expected located #496 diagnostic at 2:32: {diags:?}"
    );
    assert!(
        diags
            .iter()
            .all(|d| !d.message.contains("This match has no arms")),
        "must not emit the false armless-match diagnostic: {diags:?}"
    );
}

#[cfg(unix)]
#[path = "project_tests.rs"]
mod project_tests;
