use super::*;

/// A file of this repository, named relative to its root: its path, for a
/// `file://` URI, and its text.
fn repo_file(relative: &str) -> (PathBuf, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../..")
        .join(relative);
    let source =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    (path, source)
}

#[test]
fn module_files_use_the_assembled_project_graph() {
    let (path, source) =
        repo_file("target/downstream/osprey-examples/src/osprey/examples/talon/backend/main.ospml");
    let uri = format!("file://{}", path.display());
    let diagnostics = compute(&source, &uri, U16);
    // The backend is lint-clean, and its `Ledger::`, `Api::` and `Metrics::`
    // references resolve only through talon's project graph.
    assert_warnings(&diagnostics, &[]);
    let standalone = compute(&source, "file:///no/project/main.ospml", U16);
    assert!(
        standalone
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("Ledger::")),
        "outside its project the backend's modules are unresolved: {standalone:?}"
    );
    // `bank` spans five folders by design, and talon's `osprey.toml` sets
    // `namespace-folder-drift = "allow"` ([LINT-LEVELS]).
    assert!(
        !diagnostics
            .iter()
            .any(|d| d.code.as_deref() == Some("namespace-folder-drift")),
        "talon's lint levels allow namespace-folder-drift: {diagnostics:?}"
    );
}

#[cfg(unix)]
#[test]
fn module_bearing_files_outside_project_roots_are_assembled_standalone() {
    // The bank's suites are their own project rooted at `test/`, importing
    // the real `bank::Accounts` from `../src/domain`: the LSP must assemble
    // that graph, not check the raw AST and spray unknown identifiers. The
    // inferred implementations carry no redundant annotations, every export
    // is documented, and the `_` handler parameters leave nothing unused.
    let (path, source) = repo_file("target/downstream/osprey-examples/src/osprey/examples/talon/backend/test/accounts.test.ospml");
    let diagnostics = compute(&source, &format!("file://{}", path.display()), U16);
    assert_warnings(&diagnostics, &[]);
    // The editor regression: a self-contained suite with no manifest above it
    // defines `module Money` and calls `Money::positive`. `osprey <file>
    // --check` and `osprey test` accept it via single-source assembly; the
    // LSP must not spray ``Money::positive` is not defined here. Check its spelling, or define or import it before this line.`.
    let uri = "file:///osprey-standalone-suite/money.test.ospml";
    // This edited buffer retains one intentional redundant signature, on a
    // private helper, so warning identity and source mapping stay exact. The
    // exported member's signature is API and is never reported
    // ([TYPE-ANNOTATION-REDUNDANT]).
    let source = "namespace test\n\n(** Amounts. *)\nmodule Money\n    (** Whether `cents` is above zero.\n    # Examples\n    ```osprey\n    print (Money::positive 1)\n    ```\n    *)\n    export positive : int -> bool\n    positive cents = above cents\n    above : int -> bool\n    above cents = cents > 0\n\ntest \"positive\" (\\() => expect (Money::positive 1) true)\n";
    assert_redundant_annotations(
        &compute(source, uri, U16),
        &[(
            "The type signature on `test::Money::above` is not needed because Osprey already infers `(int) -> bool`. Remove it.",
            (12, 4, 12, 23),
        )],
    );
    let inferred = source
        .replace("    export positive : int -> bool\n", "")
        .replace("    positive cents =", "    export positive cents =")
        .replace("    above : int -> bool\n", "");
    assert_warnings(&compute(&inferred, uri, U16), &[]);
}

/// `compute` answers at least one diagnostic carrying `code` for `source` at `uri`.
fn assert_code(source: &str, uri: &str, code: &str) {
    let diagnostics = compute(source, uri, U16);
    assert!(
        diagnostics
            .iter()
            .any(|item| item.code.as_deref() == Some(code)),
        "{diagnostics:?}"
    );
}

#[cfg(unix)]
#[test]
fn project_diagnostics_map_resolution_and_type_errors_to_the_open_file() {
    let (main_path, main) =
        repo_file("target/downstream/osprey-examples/src/osprey/examples/talon/backend/main.ospml");
    assert!(main.contains("namespace bank\n"));
    let unresolved = main.replace(
        "namespace bank\n",
        "namespace bank\nimport \"missing/web\" as web\n",
    );
    assert_code(
        &unresolved,
        &format!("file://{}", main_path.display()),
        "project-error",
    );

    let served = "served = Metrics::track (\\() => boot daemon port)";
    assert!(
        main.contains(served),
        "talon main.ospml no longer has `{served}`"
    );
    let ill_typed = main.replace(served, "served = Metrics::track 42");
    assert_code(
        &ill_typed,
        &format!("file://{}", main_path.display()),
        "type-error",
    );

    let source = "print(missing)\n";
    let project = AssembledProject {
        source_dependencies: Vec::new(),
        method_candidates: Vec::new(),
        warnings: Vec::new(),
        state_boundaries: Vec::new(),
        program: osprey_syntax::parse_program(source).program,
        backend: None,
        entry_prologue: Vec::new(),
        entry_source: 0,
        sources: vec![osprey_project::SourceMetadata {
            index: 0,
            path: PathBuf::from("entry.osp"),
            flavor: osprey_syntax::Flavor::Default,
            source: source.to_string(),
            global_line_start: 1,
            global_line_end: 1,
            discipline: None,
        }],
        source_name_by_mangled: std::collections::BTreeMap::new(),
        public_api: std::collections::BTreeMap::new(),
        documentation_bindings: Vec::new(),
    };
    let errors = osprey_types::check_program(&project.program);
    let warnings = crate::warning_actions::Warnings::none();
    let diagnostics = assembled_type_errors(
        source,
        Path::new("entry.osp"),
        &project,
        &errors,
        &warnings,
        PositionEncoding::Utf16,
    );
    assert!(!diagnostics.diagnostics.is_empty(), "{diagnostics:?}");
    assert!(assembled_type_errors(
        source,
        Path::new("other.osp"),
        &project,
        &errors,
        &warnings,
        PositionEncoding::Utf16,
    )
    .diagnostics
    .is_empty());
}

#[test]
fn file_uri_decoding_is_strict_and_handles_spaces() {
    assert_eq!(
        file_path("file:///tmp/with%20space/a.osp"),
        Some(PathBuf::from("/tmp/with space/a.osp"))
    );
    assert_eq!(
        file_path("file:///tmp/with%2fslash.osp"),
        Some(PathBuf::from("/tmp/with/slash.osp"))
    );
    assert!(file_path("untitled:buffer").is_none());
    assert!(file_path("file:///tmp/bad%GG.osp").is_none());
    assert!(file_path("file:///tmp/truncated%.osp").is_none());
}

#[test]
fn graphics_examples_discharge_arithmetic_effects() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../target/downstream/osprey-examples/src/osprey/examples/graphics");
    for scene in ["character", "kali", "opal"] {
        let path = root.join(scene).join("scene.osp");
        let source = std::fs::read_to_string(&path)?;
        let uri = format!("file://{}", path.display());
        let errors: Vec<_> = compute(&source, &uri, U16)
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{scene}: {errors:?}");
    }
    Ok(())
}

// Implements [LSP-DIAGNOSTICS]: an unknown name belongs to its physical source,
// including helpers written in a different syntax flavor from the entry file.
#[test]
fn unknown_names_in_cross_flavor_helpers_keep_their_physical_owner(
) -> Result<(), Box<dyn std::error::Error>> {
    for (extension, source) in [
        ("osp", "fn increment(value) = missingName\n"),
        ("ospml", "increment value = missingName\n"),
        (
            "py",
            "# osprey: flavor=python\ndef increment(value):\n    return missingName\n",
        ),
    ] {
        let fixture = crate::test_support::ProjectFixture::new("osp")?;
        let entry = "let total = increment(3)\n";
        let entry_uri = fixture.write("main", entry)?;
        let helper = fixture.root.join(format!("src/helper.{extension}"));
        std::fs::write(&helper, source)?;
        let helper_uri = lspkit_server::uri::path_to_uri(&helper)?;
        let helper_errors = compute(source, &helper_uri, U16);
        assert!(
            helper_errors
                .iter()
                .any(|error| error.severity == Severity::Error
                    && error.message.contains("`missingName` is not defined here. Check its spelling, or define or import it before this line.")),
            "{extension} helper lost its own error: {helper_errors:?}"
        );
        let entry_errors = compute(entry, &entry_uri, U16);
        assert!(
            !entry_errors
                .iter()
                .any(|error| error.message.contains("missingName")),
            "{extension} helper's error was falsely attributed to entry: {entry_errors:?}"
        );
    }
    Ok(())
}

fn load_error(path: &Path, line: usize, message: &str) -> ProjectError {
    ProjectError {
        message: message.into(),
        path: Some(path.to_path_buf()),
        line: Some(line),
        column: Some(0),
    }
}

/// [LSP-DIAGNOSTICS] #475: an error in one source of a project is reported once, on that
/// source, where it is; every other file of the project stays quiet about it, since the
/// server publishes the owner too, wherever it lives. A manifest error, or one in a file that
/// does not exist, is one notice per file, never one copy per error.
#[test]
fn a_siblings_load_errors_are_reported_once_on_their_own_file() {
    let root = std::env::temp_dir().join("osprey-lsp-475/cli");
    std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        root.join("osprey.toml"),
        "[project]\nsource_roots = [\"lib\"]\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(root.join("../.git")).unwrap_or_else(|e| panic!("{e}"));
    let (lock, add) = (root.join("lib/lock.osp"), root.join("lib/add.osp"));
    std::fs::create_dir_all(root.join("lib")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&lock, "use\n").unwrap_or_else(|e| panic!("{e}"));
    let source = "fn add(a, b) = a + b\n";
    let errors = [
        load_error(&lock, 3, "syntax error near 'use'"),
        load_error(&lock, 9, "'export' is reserved for the module system"),
    ];
    let on_owner = project_load_errors(source, &lock, &errors, PositionEncoding::Utf16);
    assert_eq!(on_owner.len(), 2, "{on_owner:?}");
    assert!(on_owner.iter().all(|d| d.range.0 > 0), "{on_owner:?}");
    let on_sibling = project_load_errors(source, &add, &errors, PositionEncoding::Utf16);
    assert!(
        on_sibling.is_empty(),
        "a sibling repeats its neighbour's errors: {on_sibling:?}"
    );
    let outside = root.join("../shared/src/util.osp");
    std::fs::create_dir_all(root.join("../shared/src")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&outside, "fn util(\n").unwrap_or_else(|e| panic!("{e}"));
    let (manifest, gone) = (root.join("osprey.toml"), root.join("lib/gone.osp"));
    let foreign = [
        load_error(&outside, 4, "syntax error near 'use'"),
        load_error(&outside, 7, "unknown name 'x'"),
        load_error(
            &manifest,
            1,
            "The source root `gone` in osprey.toml does not exist.",
        ),
        load_error(&gone, 2, "unknown name 'y'"),
    ];
    let summary = project_load_errors(source, &add, &foreign, PositionEncoding::Utf16);
    let [notice] = summary.as_slice() else {
        panic!("one notice expected, got {summary:?}");
    };
    assert!(
        notice.message.contains("until cli/osprey.toml:1 is fixed")
            && notice.message.contains("2 errors"),
        "{}",
        notice.message
    );
    assert!(
        !notice.message.starts_with("cannot analyze project"),
        "{}",
        notice.message
    );
}

/// A Dart file is checked by the projects whose `dart_sources` name it, also
/// from a sibling folder (#760), and a stock Dart package (`pubspec.yaml`)
/// that no `osprey.toml` owns is left alone (#766) [LSP-WORKSPACE].
#[test]
fn dart_files_are_checked_only_through_the_projects_that_list_them() {
    let repo = std::env::temp_dir().join(format!("osprey-lsp-760-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&repo));
    let write = |relative: &str, text: &str| {
        let path = repo.join(relative);
        std::fs::create_dir_all(path.parent().unwrap_or(&repo)).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
        path
    };
    std::fs::create_dir_all(repo.join(".git")).unwrap_or_else(|e| panic!("{e}"));
    drop(write(
        "frame/osprey.toml",
        "[project]\nname = \"frame\"\nsource_roots = [\".\", \"../fixtures\"]\ndart_sources = [\"widgets.dart\", \"../fixtures/buttons.dart\", \"main.dart\"]\nentry = \"main.dart\"\n",
    ));
    drop(write(
        "frame/widgets.dart",
        "// osprey: namespace=frame\n// osprey: module=Widgets\nenum MainAxisSize { min, max }\n\nclass Row {\n  final MainAxisSize mainAxisSize;\n  const Row({required this.mainAxisSize});\n}\n",
    ));
    drop(write(
        "frame/main.dart",
        "// osprey: namespace=frame\nimport 'widgets.dart';\nimport '../fixtures/buttons.dart';\n\nvoid main() {\n  print(buttons().mainAxisSize == MainAxisSize.min);\n}\n",
    ));
    let buttons_text = "// osprey: namespace=frame\n// osprey: module=Buttons\nimport '../frame/widgets.dart';\n\nRow buttons() => Row(mainAxisSize: .min);\n";
    let buttons = write("fixtures/buttons.dart", buttons_text);
    let listed = compute(
        buttons_text,
        &format!("file://{}", buttons.display()),
        PositionEncoding::Utf16,
    );
    assert!(
        listed.iter().all(|d| d.severity != Severity::Error),
        "a fixture listed by ../frame is checked in that project: {listed:?}"
    );
    drop(write("reference/pubspec.yaml", "name: reference\n"));
    let stock_text = "import 'package:flutter/material.dart';\n\nvoid main() {\n  final c = Container();\n  c.color = Colors.red;\n  var (a, b) = (1, 2);\n}\n";
    let stock = write("reference/lib/main.dart", stock_text);
    let suite = write("reference/test/main_test.dart", stock_text);
    for path in [stock, suite] {
        let shown = compute(
            stock_text,
            &format!("file://{}", path.display()),
            PositionEncoding::Utf16,
        );
        assert!(
            shown.is_empty(),
            "a pubspec package no osprey.toml owns gets no Osprey diagnostics: {shown:?}"
        );
    }
    drop(std::fs::remove_dir_all(&repo));
}

fn dart_manifest_programs(
    cache: &mut crate::project_sources::SourceCache,
    uri: &str,
) -> Result<Vec<Program>, String> {
    let sources = cache
        .load(uri, None, None)
        .ok_or("project not found")?
        .map_err(|errors| format!("{errors:?}"))?;
    assert_eq!(sources.files.len(), 2, "{sources:?}");
    assert!(sources.errors.is_empty(), "{sources:?}");
    Ok(sources
        .files
        .into_iter()
        .map(|source| source.program)
        .collect())
}

fn dart_manifest_fixture() -> std::io::Result<PathBuf> {
    let root =
        std::env::temp_dir().join(format!("osprey-lsp-manifest-edit-{}", std::process::id()));
    std::fs::create_dir_all(root.join("lib"))?;
    std::fs::write(root.join("lib/main.dart"), "void main() { print(1); }\n")?;
    std::fs::write(root.join("lib/other.dart"), "void main() { print(2); }\n")?;
    Ok(root)
}

/// [LSP-WORKSPACE] Manifest edits must refresh a Dart batch even if every
/// source file and its path stays unchanged.
#[test]
fn dart_project_reparses_unchanged_sources_after_the_manifest_entry_changes(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = dart_manifest_fixture()?;
    let manifest = root.join("osprey.toml");
    let uri = format!("file://{}", root.join("lib/main.dart").display());
    let config = "[project]\nname = \"main\"\nsource_roots = [\"lib\"]\ndart_sources = [\"lib/main.dart\", \"lib/other.dart\"]\n";
    std::fs::write(&manifest, format!("{config}entry = \"lib/main.dart\"\n"))?;
    let mut cache = crate::project_sources::SourceCache::default();
    let before = dart_manifest_programs(&mut cache, &uri)?;
    std::fs::write(&manifest, format!("{config}entry = \"lib/other.dart\"\n"))?;
    let after = dart_manifest_programs(&mut cache, &uri)?;
    let fresh = dart_manifest_programs(&mut crate::project_sources::SourceCache::default(), &uri)?;
    drop(std::fs::remove_dir_all(&root));
    assert_ne!(before, fresh);
    assert_eq!(after, fresh);
    Ok(())
}

const GAINS: &str = "/-! Gains of a unison's voices -/\nnamespace synth.Gains\n\n/-- Level. -/\ndef level (voices : Float) : Float := 1 / Float.sqrt voices\n\nend synth.Gains\n";

/// What the editor shows for the math source `name` that holds `text`, listed by a project and beside one.
fn math_shown(name: &str, text: &str) -> [Vec<Diagnostic>; 2] {
    let root = std::env::temp_dir().join(format!("osprey-lsp-{name}-{}", std::process::id()));
    let manifest = "[project]\nname = \"synth\"\nsource_roots = [\"src\"]\n";
    std::fs::create_dir_all(root.join("src")).expect("source folder");
    std::fs::write(root.join("osprey.toml"), manifest).expect("write manifest");
    std::fs::write(root.join("src/math.lean"), text).expect("write math source");
    let shown = ["src/math.lean", "math.lean"].map(|file| {
        let uri = lspkit_server::uri::path_to_uri(&root.join(file)).expect("uri");
        compute(text, &uri, U16)
    });
    std::fs::remove_dir_all(&root).expect("remove fixture");
    shown
}

/// [MATH-CODE-SOURCES]: a `.lean` math source is Lean, whether a project lists it or not (#1035).
#[test]
fn a_lean_math_source_is_read_as_the_compiler_reads_it() {
    let kernels = include_str!("../../../osprey-math/tests/fixtures/Kernels.lean");
    for (name, text) in [("kernels", kernels), ("gains", GAINS)] {
        for found in math_shown(name, text) {
            assert!(found.is_empty(), "{name}: {found:?}");
        }
    }
}

/// [MATH-CODE-REFUSALS]: its only faults are the generator's, at their place in the Lean text.
#[test]
fn a_refused_lean_math_source_shows_the_generator_s_one_message() {
    let refused = GAINS.replace("Float.sqrt voices", "Float.sqrt nobody");
    for found in math_shown("refused", &refused) {
        let [error] = found.as_slice() else {
            panic!("expected one refusal: {found:?}");
        };
        assert_eq!((error.severity, error.range.0), (Severity::Error, 4));
        assert!(error.message.contains("nobody"), "{}", error.message);
    }
}
