use super::*;
use osprey_types::{
    LintLevel as L, LintLevels, UNDOCUMENTED_EXPORT as DOC, UNEXAMPLED_EXPORT as EX,
};

#[test]
fn parses_project_and_module_policy() {
    // Implements [MODULES-PROJECT].
    let text = "[project]\nname = \"billing\"\nsource_roots = [\"src\", \"generated\"]\n\
                default_namespace = \"billing\"\nentry = \"src/main.ospml\"\nflavor = \"ml\"\n\
                [modules]\nallow_wildcard_imports = true\n";
    let config = ProjectConfig::parse(text, Path::new("/tmp/app/osprey.toml"));
    let config = match config {
        Ok(value) => value,
        Err(errors) => panic!("unexpected manifest errors: {errors:?}"),
    };
    assert_eq!(config.name, "billing");
    assert_eq!(config.source_roots.len(), 2);
    assert_eq!(config.entry, Some(PathBuf::from("src/main.ospml")));
    assert_eq!(config.flavor, Some(Flavor::Ml));
    assert!(config.allow_wildcard_imports);
}

#[test]
fn lint_levels_default_by_project_kind_and_obey_the_lints_table() {
    // Implements [LINT-LEVELS].
    let app = levels("[project]\nname = \"app\"\n");
    assert!(!app.package);
    assert_eq!((app.level(DOC), app.level(EX)), (L::Allow, L::Allow));
    assert_eq!(app.level("closing-run"), L::Warn);
    let package = levels("[project]\nname = \"p\"\n[package]\nname = \"@o/p\"\n");
    assert!(package.package);
    // A package's manifest raises unexampled-export to deny in `[lints]`.
    assert_eq!((package.level(DOC), package.level(EX)), (L::Deny, L::Warn));
    assert_eq!(package.level("closing-run"), L::Warn);
    assert_eq!(
        (app.level("state-boundary"), package.level("state-boundary")),
        (L::Info, L::Info)
    );
    the_lints_table_sets_levels();
    the_lints_table_refuses_unknown_levels();
}

fn levels(text: &str) -> LintLevels {
    ProjectConfig::parse(text, Path::new("/p/osprey.toml")).map_or_default(|config| config.lints)
}

fn the_lints_table_refuses_unknown_levels() {
    let bad = ProjectConfig::parse(
        "[lints]\nundocumented-export = \"loud\"\nclosing-run = bare\n",
        Path::new("/p/osprey.toml"),
    );
    assert_eq!(bad.map_err(|errors| errors.len()), Err(2));
}

fn the_lints_table_sets_levels() {
    let tuned = levels(
        "[package]\nname = \"@o/p\"\n[lints]\nundocumented-export = \"warn\"\n\
         unexampled-export = \"info\"\nclosing-run = \"allow\"\nclosing-run = \"info\"\n",
    );
    assert_eq!(tuned.level(DOC), L::Warn);
    assert_eq!(tuned.level(EX), L::Info);
    assert_eq!(tuned.level("closing-run"), L::Info, "a later entry wins");
    let strict_app = levels("[lints]\nundocumented-export = \"deny\"\n");
    assert_eq!(
        (strict_app.level(DOC), strict_app.level(EX)),
        (L::Deny, L::Allow)
    );
}

#[test]
fn reports_bad_supported_values_and_ignores_other_sections() {
    let text = "[project]\nname = bare\n[package]\nversion = nope\n\
                [modules]\nallow_wildcard_imports = maybe\nflavor \"ml\"\n";
    let errors = ProjectConfig::parse(text, Path::new("osprey.toml"));
    let errors = match errors {
        Ok(value) => panic!("expected errors, got {value:?}"),
        Err(errors) => errors,
    };
    assert_eq!(
        errors.len(),
        3,
        "the assignment-less line is the third fault"
    );
}

#[test]
fn parses_discipline_selection_registry_and_dependencies() {
    // Implements [TYPES-DISCIPLINE-SELECT] and [TYPES-DISCIPLINE-REGISTRY].
    let text = "[project]\nname = \"proofs\"\ntypes = \"bounded\"\n\
                [dependencies]\n\"@osprey/bounded\" = { path = \"../bounded\" }\n\
                \"@osprey/testing\" = { epoch = 1, min_release = 1 }\n\
                [discipline]\nname = \"bounded\"\nchecker = \"src/checker.ospml\"\n\
                unknown_field = 1\ntimeout_seconds = 30\n";
    let config = parsed(text);
    assert_eq!(config.types.as_deref(), Some("bounded"));
    assert_eq!(
        config.dependencies,
        vec![
            dependency("@osprey/bounded", Some("../bounded")),
            dependency("@osprey/testing", None),
        ]
    );
    assert_eq!(config.discipline, Some(bounded_checker()));
}

fn bounded_checker() -> DisciplineDecl {
    DisciplineDecl {
        name: "bounded".into(),
        checker: "src/checker.ospml".into(),
        timeout_seconds: 30,
    }
}

fn dependency(name: &str, path: Option<&str>) -> Dependency {
    Dependency {
        name: name.into(),
        path: path.map(Into::into),
    }
}

fn parsed(text: &str) -> ProjectConfig {
    let outcome = ProjectConfig::parse(text, Path::new("/tmp/app/osprey.toml"));
    assert!(outcome.is_ok(), "unexpected manifest errors: {outcome:?}");
    outcome.unwrap_or_else(|_| ProjectConfig::for_root(Path::new(".")))
}

fn errors_of(text: &str) -> Vec<ProjectError> {
    match ProjectConfig::parse(text, Path::new("/tmp/app/osprey.toml")) {
        Err(errors) => errors,
        Ok(_) => Vec::new(),
    }
}

/// The source line of the one error `text` reports; a manifest bug that
/// reports none or many fails here rather than in a caller's assertion.
fn error_line_of(text: &str) -> Option<usize> {
    let errors = errors_of(text);
    assert_eq!(errors.len(), 1, "{text}: {errors:?}");
    errors.first().and_then(|error| error.line)
}

#[test]
fn decodes_escaped_backslashes_and_quotes_in_supported_values() {
    let text =
        "[project]\nname = \"a\\\\b\"\nsource_roots = [\"C:\\\\work\\\\x\", \"q\\\"uote\"]\n\
                entry = \"src\\\\main.ospml\"\n";
    let config = parsed(text);
    assert_eq!(config.name, "a\\b");
    assert_eq!(
        config.source_roots,
        vec![PathBuf::from("C:\\work\\x"), PathBuf::from("q\"uote")]
    );
    assert_eq!(config.entry, Some(PathBuf::from("src\\main.ospml")));
}

#[test]
fn keeps_commas_and_hashes_inside_strings_and_strips_real_comments() {
    let text = "[project] # the section\nname = \"keep # this\" # trailing note\n\
                source_roots = [\"comma,inside\", \"hash#inside\"]\n";
    let config = parsed(text);
    assert_eq!(config.name, "keep # this");
    assert_eq!(
        config.source_roots,
        vec![PathBuf::from("comma,inside"), PathBuf::from("hash#inside")]
    );
}

#[test]
fn dependency_tables_reject_fields_without_equals_and_duplicate_paths() {
    for line in [
        "\"@o/p\" = { path \"../pkg\" }",
        "\"@o/p\" = { path = \"a\", path = \"b\" }",
        "\"@o/p\" = { , }",
        "\"@o/p\" = { = \"x\" }",
    ] {
        let text = format!("[dependencies]\n{line}\n");
        assert_eq!(error_line_of(&text), Some(2), "{line}");
    }
}

#[test]
fn dependency_tables_keep_pathless_registry_and_trailing_comma_forms() {
    let text = "[dependencies]\n\"@o/registry\" = { epoch = 1, min_release = 1 }\n\"@o/path\" = { path = \"../pkg\", }\n\"@o/empty\" = {}\n";
    let config = parsed(text);
    let paths: Vec<_> = config
        .dependencies
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    assert_eq!(paths, vec![None, Some(PathBuf::from("../pkg")), None]);
}

#[test]
fn dependency_tables_accept_quoted_and_escaped_quoted_path_keys() {
    let text = "[dependencies]\n\"@o/quoted\" = { \"path\" = \"../pkg\" }\n\
                \"@o/escaped\" = { \"\\u0070ath\" = \"../other\" }\n\
                \"@o/bare\" = { path = \"../bare\" }\n";
    let config = parsed(text);
    let paths: Vec<_> = config
        .dependencies
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    assert_eq!(
        paths,
        vec![
            Some(PathBuf::from("../pkg")),
            Some(PathBuf::from("../other")),
            Some(PathBuf::from("../bare")),
        ]
    );
}

#[test]
fn quoted_names_and_unknown_keys_may_hold_equals() {
    let text = "[dependencies]\n\"@o/p=q\" = { \"metadata=tag\" = \"ignored\", path = \"../pkg\" }\n\"@o/plain\" = { \"metadata=tag\" = \"ignored\" }\n\"@o/emptykey\" = { \"\" = \"ignored\", path = \"../empty\" }\n";
    let config = parsed(text);
    let named: Vec<_> = config
        .dependencies
        .iter()
        .map(|entry| (entry.name.as_str(), entry.path.as_deref()))
        .collect();
    assert_eq!(named.len(), 3, "every dependency keeps its name and path");
    assert_eq!(named.first(), Some(&("@o/p=q", Some(Path::new("../pkg")))));
    assert_eq!(named.get(1), Some(&("@o/plain", None)));
    assert_eq!(
        named.get(2),
        Some(&("@o/emptykey", Some(Path::new("../empty"))))
    );
}

#[test]
fn dependency_tables_refuse_a_path_declared_under_two_spellings() {
    for line in [
        "\"@o/p\" = { path = \"a\", \"path\" = \"b\" }",
        "\"@o/p\" = { \"path\" = \"a\", path = \"b\" }",
    ] {
        let text = format!("[dependencies]\n{line}\n");
        assert_eq!(error_line_of(&text), Some(2), "{line}");
    }
}

#[test]
fn lists_accept_a_trailing_comma_but_never_empty_items() {
    let config = parsed("[project]\nsource_roots = [\"src\",]\n");
    assert_eq!(config.source_roots, vec![PathBuf::from("src")]);
    for bad in ["[,\"src\"]", "[\"src\",,\"x\"]"] {
        let text = format!("[project]\nsource_roots = {bad}\n");
        assert_eq!(errors_of(&text).len(), 1, "{bad}");
    }
}

#[test]
fn dependency_paths_may_hold_commas_and_hashes() {
    let text = "[dependencies]\n\"@osprey/deps\" = { path = \"weird,dir#1\" }\n";
    let config = parsed(text);
    assert_eq!(
        config.dependencies,
        vec![Dependency {
            name: "@osprey/deps".into(),
            path: Some("weird,dir#1".into())
        }]
    );
}

#[test]
fn malformed_escapes_name_their_own_source_line() {
    let cases = [
        ("name = \"bad\\q\"", 3),
        ("source_roots = [\"unterminated]", 3),
    ];
    for (line, number) in cases {
        let text = format!("[project]\nname = \"ok\"\n{line}\n");
        assert_eq!(error_line_of(&text), Some(number), "{line}");
    }
}

#[test]
fn discipline_timeout_defaults_and_rejects_non_numbers() {
    let text = "[discipline]\nname = \"x\"\nchecker = \"c.ospml\"\n";
    let config = ProjectConfig::parse(text, Path::new("osprey.toml"));
    assert_eq!(
        config
            .ok()
            .and_then(|c| c.discipline)
            .map(|d| d.timeout_seconds),
        Some(DEFAULT_TIMEOUT_SECONDS)
    );
    let bad = "[discipline]\ntimeout_seconds = soon\n[dependencies]\n\"@o/p\" = 3\n";
    assert_eq!(
        ProjectConfig::parse(bad, Path::new("osprey.toml"))
            .err()
            .map(|e| e.len()),
        Some(2)
    );
}
