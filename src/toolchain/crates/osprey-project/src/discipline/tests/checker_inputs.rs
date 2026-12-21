//! Checker packages and projects: build digests over every checker input,
//! inferred HM signatures and unreadable or manifest-less checkers
//! ([TYPES-DISCIPLINE-REGISTRY]).

use super::{
    apply_with, bounded, cache, inputs, one_error, requests_of, seam, source, source_at,
    temp_project, write_file, Discipline, Duration, Path, PathBuf, ProcessRunner, Request, MARKED,
    SHAPES_SIGNATURE, THM_ERASED, THM_MARKED, THM_SIGNATURE,
};

/// Fixture texts shared by the checker-package and checker-project builders
/// and the digest tests that rewrite them.
const PACKAGE_MANIFEST: &str = "[package]\nname = \"@osprey/bounded\"\n\n[discipline]\nname = \"bounded\"\nchecker = \"checker.ospml\"\n";
const PROJECT_MANIFEST: &str = "[package]\nname = \"@osprey/bounded\"\n\n[discipline]\nname = \"bounded\"\nchecker = \"checker\"\n";
const CHECKER_MANIFEST: &str =
    "[project]\nname = \"checker\"\nsource_roots = [\"src\"]\nentry = \"src/main.ospml\"\n";
const CHECKER_MANIFEST_STRICT: &str = "[project]\nname = \"checker\"\nsource_roots = [\"src\"]\nentry = \"src/main.ospml\"\n\n[modules]\nallow_wildcard_imports = false\n";
const RANGE_MAIN: &str = "namespace bounded\n\nimport bounded::Range\n\nmain () = Range::zero\n";
const RANGE_ZERO: &str = "namespace bounded\n\nmodule Range\n    export zero = 0\n";
const RANGE_ONE: &str = "namespace bounded\n\nmodule Range\n    export zero = 1\n";

/// Overwrite the checker input `relative` with `text` and return the build
/// digest the change produces.
fn digest_after_rewrite(discipline: &Discipline, relative: &str, text: &str) -> u64 {
    std::fs::write(discipline.root.join(relative), text).expect("rewrite input");
    inputs::build_digest(discipline).expect("digest")
}

/// A package on disk: manifest, entry module and one imported module whose
/// text a test rewrites.
fn checker_package(name: &str) -> PathBuf {
    let root = temp_project(name).directory;
    write_file(&root, "osprey.toml", PACKAGE_MANIFEST);
    write_file(&root, "checker.ospml", RANGE_MAIN);
    write_file(&root, "src/Range.ospml", RANGE_ZERO);
    root
}

#[test]
fn changing_an_imported_checker_module_changes_the_build_digest_and_binary_name() {
    // Implements [TYPES-DISCIPLINE-REGISTRY]: the checker is "built once ...
    // cached beside the package by content hash" of its whole build, not of
    // its entry module alone.
    let root = checker_package("build-digest");
    let discipline = bounded(&root);
    let digest = inputs::build_digest(&discipline).expect("digest");
    let same = inputs::build_digest(&discipline).expect("digest");
    assert_eq!(same, digest, "unchanged inputs keep the digest");
    let compiler = root.join("fake-compiler");
    std::fs::write(&compiler, b"compiler one").expect("compiler");
    let build_dir = root.join("build");
    let compiler_digest = inputs::compiler_digest(&compiler).expect("compiler digest");
    let built = build_dir.join(format!(
        "bounded-{digest:016x}-{compiler_digest:016x}{}",
        std::env::consts::EXE_SUFFIX
    ));
    std::fs::create_dir_all(&build_dir).expect("build dir");
    std::fs::write(&built, b"built").expect("prebuilt binary");
    let exe = std::env::consts::EXE_SUFFIX;
    // Another compiler's build is in use by that compiler (the editor's beside
    // the command line's) until it has gone unused for a week.
    let stale = [
        format!("bounded-{:016x}-{compiler_digest:016x}{exe}", digest ^ 1),
        format!("bounded-{digest:016x}-{:016x}{exe}", compiler_digest ^ 2),
    ];
    let kept = [
        format!("bounded-{digest:016x}-{:016x}{exe}", compiler_digest ^ 1),
        format!("boundedx-{digest:016x}-{compiler_digest:016x}{exe}"),
        format!("lean-{digest:016x}-{compiler_digest:016x}{exe}"),
        format!("bounded-{digest:016x}-{compiler_digest:016x}{exe}.4.0.tmp"),
        "bounded-notes.txt".to_owned(),
    ];
    for name in stale.iter().chain(&kept) {
        std::fs::write(build_dir.join(name), b"other").expect("sibling");
    }
    let unused = std::fs::File::options()
        .write(true)
        .open(build_dir.join(&stale[1]))
        .expect("another compiler's build");
    let long_ago = std::time::SystemTime::now() - Duration::from_hours(8 * 24);
    unused.set_modified(long_ago).expect("aged");
    std::fs::File::options()
        .write(true)
        .open(&built)
        .and_then(|current| current.set_modified(long_ago))
        .expect("aged current build");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let found = ProcessRunner::new(compiler, build_dir.clone()).executable(&discipline, deadline);
    let why = "a built binary is found again under the name its inputs hash to";
    assert_eq!(found.expect("reused binary"), built, "{why}");
    assert!(built.is_file(), "the current build is kept");
    let used = std::fs::metadata(&built).and_then(|file| file.modified());
    assert!(
        used.expect("modified") > long_ago + Duration::from_mins(1),
        "running a build marks it used, so no other compiler removes it"
    );
    for name in &stale {
        assert!(
            !build_dir.join(name).exists(),
            "an earlier build of the discipline is removed: {name}"
        );
    }
    for name in &kept {
        assert!(
            build_dir.join(name).is_file(),
            "another compiler's or discipline's build, an in-flight build or a stranger is kept: {name}"
        );
    }
    let after = digest_after_rewrite(&discipline, "src/Range.ospml", RANGE_ONE);
    let why = "a change to an imported module is a change to an input";
    assert_ne!(after, digest, "{why}");
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn an_unreadable_checker_entry_is_an_error_and_not_a_cache_miss() {
    let config = temp_project("cache-unreadable");
    let dir = &config.directory;
    let discipline = bounded(dir);
    let runner = ProcessRunner::new(dir.join("no-compiler"), dir.join("build"));
    let request = Request::new(&source(MARKED), &config, Vec::new());
    let error = cache::run_cached(&config, &discipline, &runner, &request)
        .expect_err("an unreadable checker is a discipline error");
    assert!(error.contains("has no readable checker at"), "{error}");
    assert!(error.contains("checker.ospml"), "{error}");
    drop(std::fs::remove_dir_all(&config.directory));
}

/// An `hm` module exporting a type and a value beside a function.
const SHAPES_HM: &str = "namespace proof\n\nmodule Shapes\n    export type Shape = Dot | Line int\n    export limit = 3\n    export size s = 1\n";
const USES_SHAPES: &str = "// osprey: types=bounded\nnamespace proof\n\nimport proof::Shapes\n\nmodule Thm\n    export zero = Shapes::size Dot\n";
/// An `hm` module that does not type-check.
const BROKEN_HM: &str = "namespace proof\n\nmodule Nat\n    export label s = listLength 1\n";

#[test]
fn an_inferred_signature_names_every_exported_item_it_leaves_out() {
    let (config, runner, registry) = seam("imports-omitted", THM_SIGNATURE, THM_ERASED);
    let sources = vec![
        source_at("src/Shapes.ospml", SHAPES_HM),
        source_at("src/Thm.ospml", USES_SHAPES),
    ];
    drop(apply_with(&config, sources, &runner, &registry));
    let import = &requests_of(&runner)[0]["imports"][0];
    assert_eq!(import["signature"], SHAPES_SIGNATURE);
    let omitted = serde_json::json!(["type Shape", "value limit"]);
    let why = "a checker is told the signature is partial";
    assert_eq!(import["omitted"], omitted, "{why}");
    assert_eq!(requests_of(&runner)[0]["version"], 3);
}

/// An `hm` module exporting two effects, one private effect and a type.
const LEDGERS_HM: &str = "namespace proof\n\nmodule Shapes\n    export type Shape = Dot | Line int\n    (** Withdrawals. *)\n    export effect Ledger\n        // how much\n        withdraw : int => int\n        control once charge : (int, string) => int\n\n    effect Hidden\n        peek : Unit => int\n\n    export effect Log\n        say : string => Unit\n\n    export size s = 1\n    export zero () = 0\n";

/// [TYPES-DISCIPLINE-BOUNDARY]: an exported effect is part of what a module
/// exports, so the signature an ML module is sealed with declares it; a
/// private effect and its operations stay out. A function of no parameters
/// takes `Unit`: ML spells no empty parameter list in a type.
#[test]
fn an_inferred_signature_declares_every_exported_effect_with_its_operations() {
    let (config, runner, registry) = seam("imports-effects", THM_SIGNATURE, THM_ERASED);
    let sources = vec![
        source_at("src/Shapes.ospml", LEDGERS_HM),
        source_at("src/Thm.ospml", USES_SHAPES),
    ];
    drop(apply_with(&config, sources, &runner, &registry));
    let import = &requests_of(&runner)[0]["imports"][0];
    let signature = "signature Shapes\n    effect Ledger\n        withdraw : int => int\n        control once charge : (int, string) => int\n    effect Log\n        say : string => Unit\n    size<t0> : (t0) -> int\n    zero : Unit -> int\n";
    assert_eq!(import["signature"], signature);
    assert_eq!(import["omitted"], serde_json::json!(["type Shape"]));
    let parsed = osprey_syntax::parse_program_with_flavor(signature, osprey_syntax::Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "the signature parses: {:?}",
        parsed.errors
    );
}

#[test]
fn an_hm_import_that_does_not_type_check_is_an_error_and_never_a_signature() {
    let (config, runner, registry) = seam("imports-broken", THM_SIGNATURE, THM_ERASED);
    let sources = vec![
        source_at("src/Nat.ospml", BROKEN_HM),
        source_at("src/Thm.ospml", THM_MARKED),
    ];
    let errors = apply_with(&config, sources, &runner, &registry).expect_err("rejected");
    let why = format!("no checker runs after an import failed: {errors:?}");
    assert_eq!(runner.calls.get(), 0, "{why}");
    let message = one_error(&errors);
    let needle = "could not be inferred for an importing checker";
    assert!(message.contains(needle), "{message}");
}

/// A checker declared as a project directory: its own manifest names the
/// entry, and the entry imports a sibling module.
fn checker_project(name: &str) -> PathBuf {
    let root = temp_project(name).directory;
    write_file(&root, "osprey.toml", PROJECT_MANIFEST);
    write_file(&root, "checker/src/main.ospml", RANGE_MAIN);
    write_file(&root, "checker/src/range.ospml", RANGE_ZERO);
    write_file(&root, "checker/osprey.toml", CHECKER_MANIFEST);
    root
}

/// A discipline whose checker is the `checker/` project directory beside
/// the package manifest.
fn checker_discipline(root: &Path) -> Discipline {
    Discipline {
        checker: root.join("checker"),
        ..bounded(root)
    }
}

#[test]
fn a_checker_project_directory_is_digested_over_its_manifest_and_every_module() {
    // Implements [TYPES-DISCIPLINE-REGISTRY]: a checker is an Osprey program
    // built by the ordinary pipeline, so it may be a project of many modules;
    // every module and the project manifest are build inputs.
    let root = checker_project("checker-dir");
    let discipline = checker_discipline(&root);
    let digest = inputs::build_digest(&discipline).expect("digest");
    let module = digest_after_rewrite(&discipline, "checker/src/range.ospml", RANGE_ONE);
    let why = "a module of the checker project is an input";
    assert_ne!(module, digest, "{why}");
    let strict = CHECKER_MANIFEST_STRICT;
    let after = digest_after_rewrite(&discipline, "checker/osprey.toml", strict);
    let why = "the checker project's manifest is an input";
    assert_ne!(after, module, "{why}");
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn a_checker_directory_without_a_manifest_is_an_error_naming_it() {
    let root = checker_project("checker-dir-no-manifest");
    std::fs::remove_file(root.join("checker/osprey.toml")).expect("remove manifest");
    let discipline = checker_discipline(&root);
    let message = inputs::build_digest(&discipline).expect_err("no manifest");
    let mentions_manifest = message.contains("checker/osprey.toml")
        || message.contains("checker") && message.contains("osprey.toml");
    assert!(mentions_manifest, "{message}");
    drop(std::fs::remove_dir_all(&root));
}

/// A Default-flavor module exporting plain, control, replayable, generic, and
/// higher-order effect operations alongside a private effect.
const DEFAULT_EFFECTS_HM: &str = r"namespace proof;

module Shapes {
    export effect Ledger {
        withdraw: fn(int) -> int
        control once charge: fn(int, string) -> int
        control abort fail: fn(string) -> never
        ping: fn() -> Unit
        apply: fn(fn(int) -> int) -> int
    }

    export effect Box<out T> {
        read: fn() -> T
    }

    effect Hidden {
        peek: fn() -> int
    }

    export fn zero() -> int = 0
}
";

#[test]
fn exported_effects_render_from_canonical_ast_across_flavors() {
    let (config, runner, registry) = seam("imports-effects-default", THM_SIGNATURE, THM_ERASED);
    let parsed_default = osprey_syntax::parse_program_with_flavor(
        DEFAULT_EFFECTS_HM,
        osprey_syntax::Flavor::Default,
    );
    assert!(
        parsed_default.errors.is_empty(),
        "default effects fixture parses: {:?}",
        parsed_default.errors
    );
    let default_source = crate::SourceFile {
        path: PathBuf::from("src/Shapes.osp"),
        flavor: osprey_syntax::Flavor::Default,
        source: DEFAULT_EFFECTS_HM.to_owned(),
        program: parsed_default.program,
        discipline: None,
    };
    let sources = vec![default_source, source_at("src/Thm.ospml", USES_SHAPES)];
    let outcome = apply_with(&config, sources, &runner, &registry);
    let requests = requests_of(&runner);
    assert!(
        !requests.is_empty(),
        "runner should receive a request; apply_with outcome: {outcome:?}"
    );
    let import = &requests[0]["imports"][0];
    let signature = import["signature"].as_str().unwrap_or_default();
    assert!(
        signature.contains("    effect Ledger\n"),
        "missing Ledger: {signature}"
    );
    assert!(
        signature.contains("        withdraw : int => int\n"),
        "missing withdraw: {signature}"
    );
    assert!(
        signature.contains("        control once charge : (int, string) => int\n"),
        "missing charge: {signature}"
    );
    assert!(
        signature.contains("        control abort fail : string => never\n"),
        "missing fail: {signature}"
    );
    assert!(
        signature.contains("        ping : Unit => Unit\n"),
        "missing ping: {signature}"
    );
    assert!(
        signature.contains("        apply : (int -> int) => int\n"),
        "missing higher-order apply: {signature}"
    );
    assert!(
        signature.contains("    effect Box out T\n        read : Unit => T\n"),
        "missing generic Box: {signature}"
    );
    assert!(!signature.contains("Hidden"), "private leaked: {signature}");
    assert_eq!(import["omitted"], serde_json::json!([]));
    let parsed = osprey_syntax::parse_program_with_flavor(signature, osprey_syntax::Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "rendered signature must parse as ML: {:?}\n{signature}",
        parsed.errors
    );
}

struct SequenceRunner {
    replies: std::cell::RefCell<std::collections::VecDeque<Result<String, String>>>,
    requests: std::cell::RefCell<Vec<String>>,
}

impl crate::discipline::CheckerRunner for SequenceRunner {
    fn run(&self, _: &Discipline, request: &str) -> Result<String, String> {
        self.requests.borrow_mut().push(request.to_string());
        self.replies
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Err("no reply".into()))
    }

    fn binary_digest(&self, _: &Discipline) -> Result<u64, String> {
        Ok(1)
    }
}

fn write_cross_package_workspace(root: &Path) {
    write_file(
        root,
        "disc/osprey.toml",
        "[package]\nname = \"@test/disc\"\n\n[discipline]\nname = \"disc\"\nchecker = \"checker.ospml\"\n",
    );
    write_file(root, "disc/checker.ospml", "main () = 0\n");
    write_file(
        root,
        "lib/osprey.toml",
        "[package]\nname = \"@test/lib\"\n\n[project]\nname = \"lib\"\nsource_roots = [\"src\"]\ndefault_namespace = \"lib\"\n\n[dependencies]\n\"@test/disc\" = {}\n",
    );
    write_file(
        root,
        "lib/src/rate.ospml",
        "// osprey: types=disc\nnamespace lib\n\nmodule Rate\n    export scale p = p\n",
    );
    write_file(
        root,
        "app/osprey.toml",
        "[package]\nname = \"@test/app\"\n\n[project]\nname = \"app\"\nsource_roots = [\"src\"]\ndefault_namespace = \"app\"\nentry = \"src/main.ospml\"\n\n[dependencies]\n\"@test/lib\" = {}\n",
    );
    write_file(
        root,
        "app/src/main.ospml",
        "namespace app\n\nimport lib::Rate\n\nmain () = Rate::scale 5000\n",
    );
}

fn parse_ml_sources(paths: Vec<PathBuf>) -> Vec<crate::SourceFile> {
    paths
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("read source");
            let parsed = osprey_syntax::parse_program_with_flavor(&text, osprey_syntax::Flavor::Ml);
            assert!(
                parsed.errors.is_empty(),
                "{}: {:?}",
                path.display(),
                parsed.errors
            );
            crate::SourceFile {
                path,
                flavor: osprey_syntax::Flavor::Ml,
                source: text,
                program: parsed.program,
                discipline: None,
            }
        })
        .collect()
}

fn canned_cross_package_runner() -> SequenceRunner {
    let module_reply = serde_json::json!({
        "version": 3,
        "result": "accepted",
        "signature": "signature Rate\n    scale : (int) -> int\n",
        "erased": {
            "flavor": "ml",
            "source": "// osprey: types=hm\nnamespace lib\n\nmodule Rate\n    export scale p = p\n"
        },
        "facts": { "Rate": "[{\"name\":\"scale\",\"params\":[\"p\"],\"bounds\":[{\"param\":\"p\",\"lo\":0,\"hi\":100}]}]" },
        "diagnostics": []
    })
    .to_string();
    let caller_reject = serde_json::json!({
        "version": 3,
        "result": "rejected",
        "diagnostics": [{
            "code": "out-of-range",
            "severity": "error",
            "line": 5,
            "column": 10,
            "message": "argument `p` to `Rate::scale` is in [5000, 5000], outside [0, 100]"
        }]
    })
    .to_string();
    SequenceRunner {
        replies: std::cell::RefCell::new(std::collections::VecDeque::from([
            Ok(module_reply),
            Ok(caller_reject),
        ])),
        requests: std::cell::RefCell::new(Vec::new()),
    }
}

#[test]
fn transitive_and_sibling_disciplines_enforce_cross_package_facts() {
    let root = temp_project("cross-pkg-facts").directory;
    write_cross_package_workspace(&root);
    let app_dir = root.join("app");
    let (config, paths) = crate::discover(&app_dir).expect("discover cross-package workspace");
    assert!(
        paths.iter().any(|path| path.ends_with("rate.ospml")),
        "lib source adopted: {paths:?}"
    );
    let registry = super::Registry::discover(&config).expect("discover transitive discipline");
    assert!(
        registry.get("disc").is_some(),
        "transitive sibling discipline registered"
    );

    let runner = canned_cross_package_runner();
    let errors = apply_with(&config, parse_ml_sources(paths), &runner, &registry)
        .expect_err("caller rejected");
    assert_eq!(errors.len(), 1, "{errors:?}");
    let message = errors.first().map_or("", |error| error.message.as_str());
    assert!(
        message.contains("disc/out-of-range") && message.contains("[5000, 5000]"),
        "cross-package caller violation: {message}"
    );
    let calls: Vec<serde_json::Value> = runner
        .requests
        .borrow()
        .iter()
        .map(|line| serde_json::from_str(line).expect("request json"))
        .collect();
    assert_eq!(calls.len(), 2, "module check + cross-package caller check");
    assert_eq!(calls[1]["mode"], "caller");
    assert_eq!(calls[1]["imports"][0]["name"], "lib::Rate");
    assert!(
        calls[1]["imports"][0]["facts"]
            .as_str()
            .is_some_and(|f| f.contains("\"scale\"")),
        "caller request carries lib::Rate facts: {}",
        calls[1]
    );

    write_file(
        &root,
        "lib/osprey.toml",
        "[package]\nname = \"@test/lib\"\n\n[project]\nname = \"lib\"\nsource_roots = [\"src\"]\ndefault_namespace = \"lib\"\n\n[dependencies]\n\"@test/disc\" = { path = \"../disc\" }\n",
    );
    let (config_path, _) = crate::discover(&app_dir).expect("discover path transitive");
    let registry_path = super::Registry::discover(&config_path).expect("discover path discipline");
    assert!(
        registry_path.get("disc").is_some(),
        "transitive path discipline registered"
    );

    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn compiler_signed_module_keeps_exported_constants_and_types() {
    // [TYPES-DISCIPLINE-SIGNED]: a checker that leaves `signature` empty lets
    // the compiler infer it; omitted exports (`let` constants and `type`s) must
    // still assemble without failing with `extra export ... requires + extra`.
    let erased = "// osprey: types=hm\nnamespace demo\n\nmodule Limits\n    export type Mode = Fast | Slow\n    export ceiling = 100\n    export double x = x + x\n";
    let marked = "// osprey: types=bounded\nnamespace demo\n\nmodule Limits\n    export type Mode = Fast | Slow\n    export ceiling = 100\n    export double x = x + x\n";
    let (config, runner, registry) = seam("compiler-signed-const", "", erased);
    let checked = apply_with(
        &config,
        vec![source_at("src/Limits.ospml", marked)],
        &runner,
        &registry,
    )
    .expect("compiler-signed module accepted");
    let assembled = crate::assemble::assemble(&config, &checked)
        .expect("exported constants and types assemble cleanly");
    assert!(
        assembled.public_api.contains_key("demo::Limits::ceiling"),
        "exported constant kept in public_api"
    );
    assert!(
        assembled.public_api.contains_key("demo::Limits::Mode"),
        "exported type kept in public_api"
    );
    drop(std::fs::remove_dir_all(&config.directory));
}
