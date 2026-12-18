//! A package names its dependencies by canonical key; in this repository their
//! source sits beside it. Nothing read `[dependencies]` for source, so
//! `osprey --check` and the language server reported every symbol from a
//! dependency as unknown, on every package that had one, while the test
//! manifests that list sibling source roots by hand stayed green.
#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::format_push_string,
    reason = "test assertions: an unwritable fixture is a test failure, not a production panic"
)]

use osprey_project::{discover, load_and_assemble, AssembledProject};
use std::fs;
use std::path::{Path, PathBuf};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "osprey-workspace-deps-{name}-{}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        Self(root)
    }

    fn package(&self, directory: &str, key: &str, extra: &str) -> PathBuf {
        let root = self.0.join(directory);
        fs::create_dir_all(root.join("src")).expect("package source directory");
        let manifest = format!(
            "[project]\nname = \"{directory}\"\nsource_roots = [\"src\"]\ndefault_namespace = \"{directory}\"\n{extra}\n[package]\nname = \"{key}\"\n"
        );
        fs::write(root.join("osprey.toml"), manifest).expect("package manifest");
        fs::write(
            root.join("src/lib.ospml"),
            format!("namespace {directory}\nwidth x = x\n"),
        )
        .expect("package source");
        root
    }

    fn package_depending(&self, directory: &str, key: &str, dependencies: &[&str]) -> PathBuf {
        let root = self.package(directory, key, "");
        let manifest = root.join("osprey.toml");
        let mut text = fs::read_to_string(&manifest).expect("manifest");
        text.push_str("\n[dependencies]\n");
        for dependency in dependencies {
            text.push_str(&format!(
                "\"{dependency}\" = {{ epoch = 1, min_release = 1 }}\n"
            ));
        }
        fs::write(manifest, text).expect("manifest");
        root
    }

    /// A package named `directory`, declaring `@o/<directory>`, that depends on
    /// a sibling `json` package whose own manifest declares `key`.
    fn depending_on_json(&self, directory: &str, key: &str) -> PathBuf {
        let _json = self.package("json", key, "");
        let dependency = format!("@o/{directory}");
        self.package_depending(directory, &dependency, &["@o/json"])
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn write_source(root: &Path, relative: &str, body: &str) {
    fs::write(root.join(relative), body).expect("source");
}

fn assembled(root: &Path) -> AssembledProject {
    load_and_assemble(root).unwrap_or_else(|errors| panic!("{errors:?}"))
}

fn found(root: &Path) -> Vec<String> {
    let (_, paths) = discover(root).unwrap_or_else(|errors| panic!("discovery: {errors:?}"));
    let mut names: Vec<String> = paths
        .iter()
        .map(|path| {
            let directory = osprey_project::paths::canonical(path)
                .expect("a discovered source exists")
                .components()
                .rev()
                .nth(2)
                .expect("package directory")
                .as_os_str()
                .to_string_lossy()
                .into_owned();
            let file = path
                .file_name()
                .expect("file")
                .to_string_lossy()
                .into_owned();
            format!("{directory}/{file}")
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_package_reaches_the_sibling_packages_it_depends_on_transitively() {
    let workspace = Workspace::new("transitive");
    let _graphics = workspace.depending_on_json("graphics", "@o/json");
    let _unrelated = workspace.package("unrelated", "@o/unrelated", "");
    let native = workspace.package_depending("native", "@o/native", &["@o/graphics"]);
    assert_eq!(
        found(&native),
        ["graphics/lib.ospml", "json/lib.ospml", "native/lib.ospml"]
    );
}

#[test]
fn a_dependency_cycle_ends_and_keeps_each_package_once() {
    let workspace = Workspace::new("cycle");
    let first = workspace.package_depending("first", "@o/first", &["@o/second"]);
    let _second = workspace.package_depending("second", "@o/second", &["@o/first"]);
    assert_eq!(found(&first), ["first/lib.ospml", "second/lib.ospml"]);
}

#[test]
fn a_sibling_directory_answers_only_to_the_key_its_own_manifest_declares() {
    let workspace = Workspace::new("identity");
    let native = workspace.depending_on_json("native", "@other/json");
    assert_eq!(found(&native), ["native/lib.ospml"]);
}

#[test]
fn a_sibling_without_a_package_table_is_no_dependency() {
    let workspace = Workspace::new("plain");
    let plain = workspace.0.join("json");
    fs::create_dir_all(plain.join("src")).expect("source directory");
    fs::write(
        plain.join("osprey.toml"),
        "[project]\nname = \"@o/json\"\nsource_roots = [\"src\"]\n",
    )
    .expect("manifest");
    write_source(&plain, "src/lib.ospml", "namespace json\nwidth x = x\n");
    let native = workspace.package_depending("native", "@o/native", &["@o/json"]);
    assert_eq!(found(&native), ["native/lib.ospml"]);
}

#[test]
fn a_dependency_with_its_own_python_sources_brings_them() {
    let workspace = Workspace::new("python");
    let numpy = workspace.package("numpy", "@o/numpy", "python_sources = [\"src/array.py\"]");
    fs::write(
        numpy.join("src/array.py"),
        "# osprey: flavor=python\nx = 1\n",
    )
    .expect("python");
    fs::write(numpy.join("src/ignored.py"), "x = 1\n").expect("python");
    let torch = workspace.package_depending("torch", "@o/torch", &["@o/numpy"]);
    assert_eq!(
        found(&torch),
        ["numpy/array.py", "numpy/lib.ospml", "torch/lib.ospml"]
    );
}

#[test]
fn an_installed_release_and_a_declared_path_stay_the_solvers_business() {
    let workspace = Workspace::new("installed");
    let installed = workspace.depending_on_json("installed", "@o/json");
    fs::create_dir_all(installed.join(".osprey/packages/@o/json/digest")).expect("install");
    assert_eq!(found(&installed), ["installed/lib.ospml"]);

    let pathed = workspace.package("pathed", "@o/pathed", "");
    let manifest = pathed.join("osprey.toml");
    let mut text = fs::read_to_string(&manifest).expect("manifest");
    text.push_str("\n[dependencies]\n\"@o/json\" = { path = \"../json\" }\n");
    fs::write(manifest, text).expect("manifest");
    assert_eq!(found(&pathed), ["pathed/lib.ospml"]);
}

/// A registry project (#441): the package client installs each release under
/// `.osprey/packages/<key>/<digest>/`, and its own dependencies beside it, so
/// `osprey --check` and the language server read them as the client's build does.
#[test]
fn a_registry_project_reads_its_installed_releases_transitively() {
    let workspace = Workspace::new("registry");
    let app = workspace.package_depending("app", "@o/app", &["@o/native"]);
    // The package client's own sub-table form, as Perception Studio writes it.
    let manifest = app.join("osprey.toml");
    let mut text = fs::read_to_string(&manifest).expect("manifest");
    text.push_str(
        "\n[dependencies.\"@o/json\"]\nepoch = 1\nmin_release = 1\ncapabilities = [\"io/files\"]\n",
    );
    fs::write(manifest, text).expect("manifest");
    let install = |key: &str, directory: &str, dependencies: &str| {
        let release = app.join(".osprey/packages").join(key).join(directory);
        fs::create_dir_all(release.join("src")).expect("release source");
        fs::write(
            release.join("osprey.toml"),
            format!("[project]\nname = \"{directory}\"\nsource_roots = [\"src\"]\n{dependencies}[package]\nname = \"{key}\"\n"),
        )
        .expect("release manifest");
        write_source(
            &release,
            "src/lib.ospml",
            &format!("namespace {directory}\nwidth x = x\n"),
        );
    };
    install(
        "@o/native",
        "native",
        "[dependencies]\n\"@o/graphics\" = { epoch = 1, min_release = 1 }\n",
    );
    install("@o/graphics", "graphics", "");
    install("@o/json", "json", "");
    assert_eq!(
        found(&app),
        [
            "app/lib.ospml",
            "graphics/lib.ospml",
            "json/lib.ospml",
            "native/lib.ospml"
        ]
    );
    // Two releases sharing a namespace are their own layouts, not this project's folder drift.
    write_source(
        &app.join(".osprey/packages/@o/json/json"),
        "src/lib.ospml",
        "namespace native\nwidest x = x\n",
    );
    write_source(&app, "src/lib.ospml", "namespace app\nfn main() = print(\"${native::width(1) + graphics::width(2) + native::widest(3)}\")\n");
    let project = assembled(&app);
    assert_eq!(project.sources.len(), 4, "{:?}", project.warnings);
    assert!(
        project
            .warnings
            .iter()
            .all(|warning| warning.rule != "namespace-folder-drift"),
        "{:?}",
        project.warnings
    );
}

#[test]
fn a_root_the_manifest_already_lists_is_not_read_twice() {
    let workspace = Workspace::new("listed");
    let native = workspace.depending_on_json("native", "@o/json");
    let manifest = native.join("osprey.toml");
    let text = fs::read_to_string(&manifest)
        .expect("manifest")
        .replace("[\"src\"]", "[\"src\", \"../json/src\"]");
    fs::write(manifest, text).expect("manifest");
    assert_eq!(found(&native), ["json/lib.ospml", "native/lib.ospml"]);
}

#[test]
fn a_namespace_shared_with_a_dependency_is_not_folder_drift() {
    let workspace = Workspace::new("drift");
    let json = workspace.package("json", "@o/json", "");
    write_source(&json, "src/lib.ospml", "namespace ui\nwidth x = x\n");
    let native = workspace.package_depending("native", "@o/native", &["@o/json"]);
    write_source(&native, "src/lib.ospml", "namespace ui\nheight x = x\n");
    let project = assembled(&native);
    assert_eq!(project.sources.len(), 2);
    assert!(
        project
            .warnings
            .iter()
            .all(|warning| warning.rule != "namespace-folder-drift"),
        "{:?}",
        project.warnings
    );

    fs::create_dir_all(native.join("src/deep")).expect("own folder");
    write_source(
        &native,
        "src/deep/more.ospml",
        "namespace ui\ndepth x = x\n",
    );
    let project = assembled(&native);
    assert!(
        project
            .warnings
            .iter()
            .any(|warning| warning.rule == "namespace-folder-drift"),
        "the project's own two folders still drift: {:?}",
        project.warnings
    );
}

fn install_release(app: &Path, key: &str, digest: &str, body: &str) {
    let release = app.join(".osprey/packages").join(key).join(digest);
    fs::create_dir_all(release.join("src")).expect("release source");
    fs::write(
        release.join("osprey.toml"),
        format!(
            "[project]\nname = \"dep\"\nsource_roots = [\"src\"]\n[package]\nname = \"{key}\"\n"
        ),
    )
    .expect("release manifest");
    write_source(&release, "src/lib.ospml", body);
}

fn write_lock(app: &Path, scope: &str, name: &str, digest: &str) {
    let lock = format!(
        "{{\"format\":0,\"packages\":[{{\"dependencies\":[],\"release\":{{\"digest\":\"{digest}\",\"epoch\":1,\"ordinal\":12,\"package\":{{\"name\":\"{name}\",\"scope\":\"{scope}\"}}}},\"surface\":[]}}],\"root\":{{\"dependencies\":[]}}}}"
    );
    fs::write(app.join("osprey.lock"), lock).expect("osprey.lock");
}

/// Exact #635 regression: when `.osprey/packages/<key>/` contains an older
/// digest that sorts alphabetically AFTER the locked digest, `osprey` must
/// select the digest pinned in `osprey.lock` (never `releases.sort(); pop()`),
/// reject ambiguous multi-digest directories when no lock pins one, reject a
/// missing locked digest instead of silently using a stale one, and reject
/// path-traversal digests in `osprey.lock`.
#[test]
fn installed_releases_follow_osprey_lock_and_reject_ambiguity() {
    let workspace = Workspace::new("lock-digest");
    let app = workspace.package_depending("app", "@o/app", &["@osprey/native"]);
    let locked_digest = "6f5b63de00000000000000000000000000000000000000000000000000000001";
    let stale_higher_digest = "d21a2bc400000000000000000000000000000000000000000000000000000002";
    install_release(
        &app,
        "@osprey/native",
        locked_digest,
        "namespace native\nlockedVal = 42\n",
    );
    install_release(
        &app,
        "@osprey/native",
        stale_higher_digest,
        "namespace native\nstaleVal = 0\n",
    );
    write_source(
        &app,
        "src/lib.ospml",
        "namespace app\nfn main() = print(\"${native::lockedVal}\")\n",
    );

    // 1. Without osprey.lock, multiple installed digests must be rejected.
    let err = discover(&app).expect_err("ambiguous multi-digest directory must error");
    assert!(
        err.iter()
            .any(|e| e.message.contains("@osprey/native") && e.message.contains("osprey.lock")),
        "expected ambiguity diagnostic naming @osprey/native and osprey.lock, got: {err:?}"
    );

    // 2. With osprey.lock pinning `sha256:6f5b63de...`, that exact digest wins
    //    even though `d21a2bc4...` sorts later alphabetically.
    write_lock(&app, "osprey", "native", &format!("sha256:{locked_digest}"));
    let paths = found(&app);
    assert_eq!(
        paths,
        [
            format!("{locked_digest}/lib.ospml"),
            "app/lib.ospml".to_owned()
        ]
    );
    let project = assembled(&app);
    assert_eq!(project.sources.len(), 2);

    // 3. If osprey.lock pins a digest not installed on disk, do NOT fall back
    //    to the stale digest.
    write_lock(
        &app,
        "osprey",
        "native",
        "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    );
    let missing = discover(&app).expect_err("missing locked digest must not fall back to stale");
    assert!(
        missing
            .iter()
            .any(|e| e.message.contains("osprey.lock") && e.message.contains("osprey-pkg fetch")),
        "expected missing-digest diagnostic, got: {missing:?}"
    );

    // 4. Path-traversal digest in osprey.lock is rejected.
    write_lock(&app, "osprey", "native", "sha256:../../outside");
    let traversal = discover(&app).expect_err("path traversal digest must be rejected");
    assert!(
        traversal
            .iter()
            .any(|e| e.message.contains("osprey.lock") && e.message.contains("digest")),
        "expected invalid-digest diagnostic, got: {traversal:?}"
    );

    // 5. Malformed osprey.lock reports a diagnostic on osprey.lock.
    fs::write(app.join("osprey.lock"), "{not json").expect("malformed lock");
    let malformed = discover(&app).expect_err("malformed osprey.lock must error");
    assert!(
        malformed
            .iter()
            .any(|e| e.message.contains("osprey.lock") && e.message.contains("malformed")),
        "expected malformed-lock diagnostic, got: {malformed:?}"
    );

    // 6. Discipline registry discovery also obeys osprey.lock over higher-sorting digests.
    let disc_app = workspace.package_depending("disc_app", "@o/disc_app", &["@o/bounded"]);
    for (digest, checker) in [
        (locked_digest, "src/locked_checker.ospml"),
        (stale_higher_digest, "src/stale_checker.ospml"),
    ] {
        let dir = disc_app.join(".osprey/packages/@o/bounded").join(digest);
        fs::create_dir_all(dir.join("src")).expect("discipline dir");
        fs::write(
            dir.join("osprey.toml"),
            format!("[project]\nname = \"bounded\"\nsource_roots = [\"src\"]\n[package]\nname = \"@o/bounded\"\n[discipline]\nname = \"bounded\"\nchecker = \"{checker}\"\n"),
        )
        .expect("discipline manifest");
    }
    write_lock(
        &disc_app,
        "o",
        "bounded",
        &format!("sha256:{locked_digest}"),
    );
    let (cfg, _) = discover(&disc_app).expect("discover discipline app");
    let registry = osprey_project::discipline::Registry::discover(&cfg).expect("registry");
    let disc = registry.get("bounded").expect("bounded discipline");
    assert!(
        disc.checker.ends_with("src/locked_checker.ospml"),
        "Registry::discover picked stale digest: {:?}",
        disc.checker
    );
}
