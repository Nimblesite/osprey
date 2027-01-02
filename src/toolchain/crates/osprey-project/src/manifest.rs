//! Minimal, dependency-free reader for the project and module sections of
//! `osprey.toml`. Unknown keys are ignored so packaging/tooling sections can
//! evolve independently of the compiler.

use crate::manifest_codec as codec;
use crate::ProjectError;
use osprey_syntax::Flavor;
use std::path::{Path, PathBuf};

/// Project assembly settings read from `osprey.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    /// Directory containing the manifest, used to resolve entry identity.
    pub directory: PathBuf,
    /// Human-readable project name.
    pub name: String,
    /// Directories scanned for production sources, relative to the manifest.
    pub source_roots: Vec<PathBuf>,
    /// Literal Python-flavor files selected without sweeping up Python tools.
    pub python_sources: Vec<PathBuf>,
    /// Literal TypeScript-flavor files selected without claiming a project's
    /// other TypeScript. Implements [FLAVOR-TS-SELECT].
    pub typescript_sources: Vec<PathBuf>,
    /// Opt-in Dart-flavor sources relative to the manifest ([FLAVOR-DART-SELECT]).
    pub dart_sources: Vec<PathBuf>,
    /// Optional default namespace for files without an explicit declaration.
    pub default_namespace: Option<String>,
    /// Optional entry source, relative to the manifest directory.
    pub entry: Option<PathBuf>,
    /// Optional source besides the entry that may hold cells ([MODULES-HOST-SOURCE]).
    pub host: Option<PathBuf>,
    /// Default memory strategy for compilation and editor diagnostics.
    pub memory: Option<String>,
    /// Optional project-wide flavor **override**, not a fallback: `parse_source`
    /// passes it as `resolve_flavor`'s `flag`, which is precedence level 1 in
    /// [FLAVOR-SELECT] (spec 0023) — the same level as `--flavor`. So it outranks
    /// both the `// osprey: flavor=` marker and the file extension, and a `.osp`
    /// file in a `flavor = "ml"` project is parsed as ML. Absent, selection falls
    /// through to marker > extension > Default per file.
    pub flavor: Option<Flavor>,
    /// Whether `::*` imports are permitted outside scripts and tests.
    pub allow_wildcard_imports: bool,
    /// `[project].types`: the type discipline of every source without a
    /// `// osprey: types=` marker ([TYPES-DISCIPLINE-SELECT], spec 0050).
    pub types: Option<String>,
    /// `[dependencies]` entries by package name; only the name and an optional
    /// local `path` are read here, the solver owns the rest (spec 0029).
    pub dependencies: Vec<Dependency>,
    /// The `[discipline]` table a package declares when it is a type discipline
    /// ([TYPES-DISCIPLINE-REGISTRY], spec 0050).
    pub discipline: Option<DisciplineDecl>,
    /// `[lints]` levels over the defaults; a `[package]` manifest is a package
    /// ([LINT-LEVELS]).
    pub lints: osprey_types::LintLevels,
    /// `[analysis] diagnostics = false` turns the editor's diagnostics off for
    /// every file under the project; the CLI still reports every error
    /// ([LSP-DIAGNOSTICS-MANIFEST]).
    pub diagnostics: bool,
}

/// Validate a package or command-line memory strategy [MEM-LINT-SELECTION].
///
/// # Errors
/// Reports the unsupported backend and lists the supported choices.
pub fn parse_memory(value: &str) -> Result<String, String> {
    match value {
        "gc" | "arc" | "ownership" => Ok(value.to_owned()),
        _ => Err(format!(
            "unknown memory backend '{value}' (available: gc, arc, ownership)"
        )),
    }
}

/// One `[dependencies]` entry as the compiler reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The `@org/name` package identity.
    pub name: String,
    /// A workspace-local package directory, relative to the manifest, used
    /// when the package is not installed under `.osprey/packages`.
    pub path: Option<PathBuf>,
}

/// The `[discipline]` table of a type-discipline package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisciplineDecl {
    /// The word after `types=`.
    pub name: String,
    /// The checker program, relative to the manifest: an Osprey program with `main`.
    pub checker: PathBuf,
    /// Per-module time limit for the checker process.
    pub timeout_seconds: u64,
}

/// The default `[discipline].timeout_seconds`.
pub(crate) const DEFAULT_TIMEOUT_SECONDS: u64 = 600;

impl ProjectConfig {
    /// The lint levels of the project nearest `path`, a source, a project
    /// directory or its manifest; a path under no manifest is an application
    /// with the default levels ([LINT-LEVELS]).
    #[must_use]
    pub fn lint_levels(path: &Path) -> osprey_types::LintLevels {
        Self::nearest(path)
            .ok()
            .flatten()
            .map_or_default(|config| config.lints)
    }

    /// Whether the project nearest `path` wants editor diagnostics; a manifest
    /// that fails to load keeps them on so its errors show
    /// ([LSP-DIAGNOSTICS-MANIFEST]).
    #[must_use]
    pub fn diagnostics_enabled(path: &Path) -> bool {
        Self::nearest(path)
            .ok()
            .flatten()
            .is_none_or(|config| config.diagnostics)
    }

    /// Load the nearest enclosing project or package manifest.
    ///
    /// # Errors
    /// Reports manifest read and configuration failures with their locations.
    pub fn nearest(path: &Path) -> Result<Option<Self>, Vec<ProjectError>> {
        let path = crate::paths::canonical_or_given(path);
        let Some(root) = path
            .ancestors()
            .find(|root| root.join("osprey.toml").is_file())
        else {
            return Ok(None);
        };
        crate::load_config(root, &root.join("osprey.toml")).map(Some)
    }

    /// Whether a saved or unsaved path belongs to the configured source roots.
    #[must_use]
    pub fn contains_source(&self, root: &Path, path: &Path) -> bool {
        crate::source::contains(root, self, path)
    }

    /// Names the source that is the project's `entry` or its `host`.
    fn assign(&mut self, role: &str, path: String) {
        let named = if role == "host" {
            &mut self.host
        } else {
            &mut self.entry
        };
        *named = Some(path.into());
    }

    /// Defaults for a manifest-free directory project.
    #[must_use]
    pub fn for_root(root: &Path) -> Self {
        let name = root
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("app")
            .to_string();
        Self {
            directory: root.to_path_buf(),
            default_namespace: Some(name.clone()),
            name,
            source_roots: vec![default_source_root(root)],
            python_sources: Vec::new(),
            typescript_sources: Vec::new(),
            dart_sources: Vec::new(),
            entry: None,
            host: None,
            memory: None,
            flavor: None,
            allow_wildcard_imports: false,
            types: None,
            dependencies: Vec::new(),
            discipline: None,
            lints: osprey_types::LintLevels::default(),
            diagnostics: true,
        }
    }

    /// Parse the supported `osprey.toml` keys.
    ///
    /// # Errors
    ///
    /// Returns every malformed supported manifest value with its source line.
    pub fn parse(text: &str, path: &Path) -> Result<Self, Vec<ProjectError>> {
        let root = path.parent().unwrap_or_else(|| Path::new("."));
        let mut config = Self::for_root(root);
        let mut errors = Vec::new();
        let mut section = String::new();
        for (line, content) in codec::logical_lines(text) {
            parse_line(&content, line, &mut section, &mut config, &mut errors);
        }
        if errors.is_empty() {
            Ok(config)
        } else {
            Err(errors)
        }
    }
}

/// `src` where there is one, else the project's own directory.
fn default_source_root(root: &Path) -> PathBuf {
    let has_src = root.join("src").is_dir();
    PathBuf::from(if has_src { "src" } else { "." })
}

fn parse_line(
    raw: &str,
    line: usize,
    section: &mut String,
    config: &mut ProjectConfig,
    errors: &mut Vec<ProjectError>,
) {
    let content = codec::strip_comment(raw).trim();
    if content.is_empty() {
        return;
    }
    if let Some(name) = content.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        section.clear();
        section.push_str(name.trim());
        config.lints.package |= section == "package";
        if let Some(Err(message)) = open_dependency_table(section, config) {
            errors.push(ProjectError::manifest(line, message));
        }
        return;
    }
    let Some((key, value)) = codec::split_assignment(content) else {
        errors.push(ProjectError::manifest(line, "expected `key = value`"));
        return;
    };
    apply_key(section, key.trim(), value.trim(), line, config, errors);
}

fn apply_key(
    section: &str,
    key: &str,
    value: &str,
    line: usize,
    config: &mut ProjectConfig,
    errors: &mut Vec<ProjectError>,
) {
    let result = match (section, key) {
        ("project", "name") => codec::parse_string(value).map(|v| config.name = v),
        ("project", "source_roots") => codec::parse_list(value).map(|roots| {
            config.source_roots = roots.into_iter().map(PathBuf::from).collect();
        }),
        ("project", "python_sources") => codec::parse_list(value).map(|paths| {
            config.python_sources = paths.into_iter().map(PathBuf::from).collect();
        }),
        ("project", "typescript_sources") => codec::parse_list(value).map(|paths| {
            config.typescript_sources = paths.into_iter().map(PathBuf::from).collect();
        }),
        ("project", "dart_sources") => codec::parse_list(value).map(|paths| {
            config.dart_sources = paths.into_iter().map(PathBuf::from).collect();
        }),
        ("project", "default_namespace") => {
            codec::parse_string(value).map(|v| config.default_namespace = Some(v))
        }
        ("project", "entry" | "host") => codec::parse_string(value).map(|v| config.assign(key, v)),
        ("project" | "package", "memory") => codec::parse_string(value)
            .and_then(|name| parse_memory(&name))
            .map(|name| config.memory = Some(name)),
        ("project", "flavor") => parse_flavor(value).map(|v| config.flavor = Some(v)),
        ("modules", "allow_wildcard_imports") => {
            parse_bool(value).map(|v| config.allow_wildcard_imports = v)
        }
        ("analysis", "diagnostics") => parse_bool(value).map(|v| config.diagnostics = v),
        ("project", "types") => codec::parse_string(value).map(|v| config.types = Some(v)),
        ("dependencies", name) => {
            parse_dependency(name, value).map(|d| config.dependencies.push(d))
        }
        (table, key) if table.starts_with(DEPENDENCY_TABLE) => {
            table_dependency_key(key, value, config)
        }
        ("discipline", key) => apply_discipline_key(key, value, config),
        ("lints", rule) => codec::parse_string(value)
            .and_then(|level| osprey_types::LintLevel::parse(&level))
            .and_then(|level| config.lints.set(rule, level)),
        _ => return,
    };
    if let Err(message) = result {
        errors.push(ProjectError::manifest(line, message));
    }
}

/// The header prefix of a `[dependencies."@org/name"]` table, the package client's other form.
const DEPENDENCY_TABLE: &str = "dependencies.";

/// Declares the dependency a `[dependencies."@org/name"]` header names; its keys follow.
fn open_dependency_table(section: &str, config: &mut ProjectConfig) -> Option<Result<(), String>> {
    let name = section.strip_prefix(DEPENDENCY_TABLE)?;
    Some(codec::parse_string(name.trim()).map(|name| {
        config.dependencies.push(Dependency { name, path: None });
    }))
}

/// One key of a dependency table: only `path` concerns the compiler.
fn table_dependency_key(key: &str, value: &str, config: &mut ProjectConfig) -> Result<(), String> {
    let Some(dependency) = config.dependencies.last_mut() else {
        return Ok(());
    };
    dependency.path = declared_path(dependency.path.take(), &format!("{key} = {value}"))?;
    Ok(())
}

/// `"@org/name" = { epoch = 1, min_release = 1 }` or `{ path = "../pkg" }`.
fn parse_dependency(name: &str, value: &str) -> Result<Dependency, String> {
    let name = codec::parse_string(name)?;
    let inner = value
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .ok_or_else(|| "expected an inline table".to_string())?;
    let mut path = None;
    for field in codec::split_items(inner)? {
        if field.is_empty() {
            return Err("an empty field in an inline table".to_string());
        }
        path = declared_path(path, field)?;
    }
    Ok(Dependency { name, path })
}

/// The dependency path after one field: no `=` or a second `path` is a fault.
fn declared_path(path: Option<PathBuf>, field: &str) -> Result<Option<PathBuf>, String> {
    let (key, value) = codec::split_assignment(field)
        .ok_or_else(|| format!("expected `key = value` in an inline table, got `{field}`"))?;
    if codec::key_name(key)? != "path" {
        return Ok(path);
    }
    if path.is_some() {
        return Err("a dependency declares `path` twice".to_string());
    }
    Ok(Some(codec::parse_string(value.trim())?.into()))
}

fn apply_discipline_key(key: &str, value: &str, config: &mut ProjectConfig) -> Result<(), String> {
    let decl = config.discipline.get_or_insert_with(|| DisciplineDecl {
        name: String::new(),
        checker: PathBuf::new(),
        timeout_seconds: DEFAULT_TIMEOUT_SECONDS,
    });
    match key {
        "name" => codec::parse_string(value).map(|v| decl.name = v),
        "checker" => codec::parse_string(value).map(|v| decl.checker = PathBuf::from(v)),
        "timeout_seconds" => value
            .parse::<u64>()
            .map(|v| decl.timeout_seconds = v)
            .map_err(|error| format!("expected a whole number of seconds ({error})")),
        _ => Ok(()),
    }
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err("expected `true` or `false`".to_string()),
    }
}

fn parse_flavor(value: &str) -> Result<Flavor, String> {
    codec::parse_string(value)?.parse()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        use osprey_types::{LintLevel as L, UNDOCUMENTED_EXPORT as DOC, UNEXAMPLED_EXPORT as EX};
        let parse = |text: &str| ProjectConfig::parse(text, Path::new("/p/osprey.toml"));
        let levels = |text: &str| parse(text).map_or_default(|config| config.lints);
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
        let bad = parse("[lints]\nundocumented-export = \"loud\"\nclosing-run = bare\n");
        assert_eq!(bad.map_err(|errors| errors.len()), Err(2));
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
        let config = match ProjectConfig::parse(text, Path::new("/tmp/app/osprey.toml")) {
            Ok(value) => value,
            Err(errors) => panic!("unexpected manifest errors: {errors:?}"),
        };
        assert_eq!(config.types.as_deref(), Some("bounded"));
        assert_eq!(
            config.dependencies,
            vec![
                Dependency {
                    name: "@osprey/bounded".into(),
                    path: Some("../bounded".into())
                },
                Dependency {
                    name: "@osprey/testing".into(),
                    path: None
                },
            ]
        );
        assert_eq!(
            config.discipline,
            Some(DisciplineDecl {
                name: "bounded".into(),
                checker: "src/checker.ospml".into(),
                timeout_seconds: 30,
            })
        );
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
}
