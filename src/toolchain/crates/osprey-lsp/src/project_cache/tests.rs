use super::ProjectCache;
use osprey_project::ProjectConfig;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A project on disk under a name no other test uses.
fn project(suffix: &str, namespace: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "osprey-lsp-cache-{}-{:?}-{suffix}",
        std::process::id(),
        std::thread::current().id()
    ));
    let sources = root.join("src");
    drop(std::fs::remove_dir_all(&root));
    std::fs::create_dir_all(&sources).expect("create the project");
    std::fs::write(
        root.join("osprey.toml"),
        format!(
            "[project]\nname = \"cache\"\nsource_roots = [\"src\"]\ndefault_namespace = \"{namespace}\"\nentry = \"src/main.ospml\"\n"
        ),
    )
    .expect("write the manifest");
    std::fs::write(sources.join("main.ospml"), "main () = print \"one\"\n").expect("write main");
    std::fs::write(sources.join("helper.ospml"), "double x = x * 2\n").expect("write helper");
    root
}

fn loaded(root: &Path) -> (ProjectConfig, Vec<Arc<osprey_project::SourceFile>>) {
    match osprey_project::load(root) {
        Ok((config, files)) => (config, files.into_iter().map(Arc::new).collect()),
        Err(errors) => panic!("the temporary project must load: {errors:?}"),
    }
}

/// Each uri's project loaded and checked through `cache`, in order — the
/// alternating entries are what prove separate cache slots, not repeats.
fn checked_in_turn(cache: &ProjectCache, uris: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    for uri in uris {
        let sources = cache
            .sources(uri, None, None)
            .ok_or("missing project")?
            .map_err(|errors| format!("{errors:?}"))?;
        let checked = cache.checked(&sources.root, &sources.config, &sources.files);
        assert!(checked.assembled.is_ok(), "{checked:?}");
    }
    Ok(())
}

/// Every open file of a project republishes on every keystroke, and each
/// answer needs the whole project assembled, checked and proved. Measured
/// on osprey-examples' `talon/backend`, one such answer takes about 6 s, so the
/// tenth open file must not buy a tenth of those.
#[test]
fn open_siblings_of_one_project_share_a_single_analysis() {
    let root = project("siblings", "batch");
    let (config, sources) = loaded(&root);
    let cache = ProjectCache::default();
    for _ in 0..3 {
        drop(cache.checked(&root, &config, &sources));
    }
    let performed = cache.analyses();
    drop(std::fs::remove_dir_all(&root));
    assert_eq!(
        performed, 1,
        "three open siblings analysed {performed} times"
    );
}

/// The manifest decides namespaces, entry and flavor, so an edit to it
/// changes the answer for buffers whose own text never moved. Keying on the
/// sources alone republished the previous project's diagnostics.
#[test]
fn a_manifest_edit_is_not_answered_from_the_previous_analysis() {
    let root = project("manifest", "before");
    let (config, sources) = loaded(&root);
    let cache = ProjectCache::default();
    let first = cache.checked(&root, &config, &sources);
    let renamed = ProjectConfig {
        default_namespace: Some("after".to_owned()),
        ..config
    };
    let second = cache.checked(&root, &renamed, &sources);
    let performed = cache.analyses();
    drop(std::fs::remove_dir_all(&root));
    assert_eq!(
        performed, 2,
        "the renamed project was analysed {performed} times"
    );
    assert!(
        !Arc::ptr_eq(&first, &second),
        "a manifest edit reused the previous analysis"
    );
}

#[test]
fn separate_projects_keep_their_analysis_when_requests_alternate(
) -> Result<(), Box<dyn std::error::Error>> {
    let first = crate::test_support::ProjectFixture::new("osp")?;
    let second = crate::test_support::ProjectFixture::new("osp")?;
    let a = first.write("main", "fn main() = print(\"one\")\n")?;
    let b = second.write("main", "fn main() = print(\"two\")\n")?;
    let cache = ProjectCache::default();
    checked_in_turn(&cache, &[&a, &b, &a, &b])?;
    assert_eq!((cache.parses(), cache.analyses()), (2, 2));
    Ok(())
}

/// The diagnostics sweep checks every closed file of the repository, one
/// project after another. Pinning each project's analysis and syntax made
/// an idle server on this repository grow past 5 GB. A closed project's
/// memory is released once the sweep moves on, while the project of an open
/// document stays answered from its one analysis.
#[test]
fn the_sweep_releases_closed_projects_and_keeps_open_ones() -> Result<(), Box<dyn std::error::Error>>
{
    let open = crate::test_support::ProjectFixture::new("osp")?;
    let edited = open.write("main", "fn main() = print(\"open\")\n")?;
    let edited = edited.as_str();
    let closed = (0..12)
        .map(|_| crate::test_support::ProjectFixture::new("osp"))
        .collect::<Result<Vec<_>, _>>()?;
    let swept = closed
        .iter()
        .enumerate()
        .map(|(n, fixture)| fixture.write("main", &format!("fn main() = print(\"{n}\")\n")))
        .collect::<Result<Vec<_>, _>>()?;
    let cache = ProjectCache::default();
    cache.opened(edited, true);
    checked_in_turn(&cache, &[edited])?;
    assert_eq!(cache.retained(), (1, 1), "the open project alone");
    for (n, uri) in swept.iter().enumerate() {
        checked_in_turn(&cache, &[uri, edited])?;
        let (analyses, parsed) = cache.retained();
        assert!(analyses <= 5, "after {n}: {analyses} analyses pinned");
        assert!(parsed <= 5, "after {n}: {parsed} parsed files pinned");
    }
    assert_eq!(cache.analyses(), 13, "the open project was re-analysed");
    let first = swept.first().ok_or("no swept project")?;
    checked_in_turn(&cache, &[first, edited])?;
    assert_eq!(cache.analyses(), 14, "an evicted project is analysed again");
    cache.opened(edited, false);
    checked_in_turn(
        &cache,
        swept
            .get(1..6)
            .ok_or("too few swept projects")?
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
    )?;
    let (analyses, parsed) = cache.retained();
    assert!(
        analyses <= 4 && parsed <= 4,
        "a closed tab stays pinned: {analyses}/{parsed}"
    );
    Ok(())
}

/// One project whose document `main` stays open and twelve closed ones, with
/// the URI of each one's entry.
struct Swept {
    _projects: Vec<crate::test_support::ProjectFixture>,
    open: String,
    closed: Vec<String>,
}

fn swept() -> Result<Swept, Box<dyn std::error::Error>> {
    let projects = (0..13)
        .map(|_| crate::test_support::ProjectFixture::new("osp"))
        .collect::<Result<Vec<_>, _>>()?;
    let mut closed = (0..)
        .zip(&projects)
        .map(|(n, one)| one.write("main", &format!("fn main() = print(\"{n}\")\n")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Swept {
        open: closed.remove(0),
        closed,
        _projects: projects,
    })
}

/// Once nothing is left to check, only the projects of open documents keep
/// their check, and closing a tab unpins its project (#1030).
#[test]
fn at_rest_only_the_projects_of_open_documents_keep_their_check(
) -> Result<(), Box<dyn std::error::Error>> {
    let projects = swept()?;
    let (edited, cache) = (projects.open.as_str(), ProjectCache::default());
    let closed: Vec<_> = projects.closed.iter().map(String::as_str).collect();
    cache.opened(edited, true);
    checked_in_turn(&cache, &[&[edited], closed.as_slice()].concat())?;
    cache.rest();
    assert_eq!(cache.retained().0, 1, "the open project alone");
    checked_in_turn(&cache, &[edited])?;
    assert_eq!(cache.analyses(), 13, "it is not analysed again");
    cache.opened(edited, false);
    checked_in_turn(&cache, &closed)?;
    let analyses = cache.retained().0;
    assert!(analyses <= 2, "a closed tab pins its check: {analyses}");
    cache.rest();
    assert_eq!(cache.retained().0, 0, "nothing is open");
    Ok(())
}

/// A file of a shared project (`testing/src`, a workspace package) that
/// many projects list as a source: an open tab of it must not pin every
/// project that includes it, only its own project and the recent ones.
#[test]
fn an_open_shared_file_does_not_pin_its_dependents() -> Result<(), Box<dyn std::error::Error>> {
    let shared = crate::test_support::ProjectFixture::new("osp")?;
    let _main = shared.write("main", "fn main() = print(twice(1))\n")?;
    let lib = shared.write("lib", "fn twice(x) = x * 2\n")?;
    let name = shared
        .root
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("name")?;
    let dependents = (0..12)
        .map(|_| crate::test_support::ProjectFixture::new("osp"))
        .collect::<Result<Vec<_>, _>>()?;
    let cache = ProjectCache::default();
    cache.opened(&lib, true);
    for (n, dependent) in dependents.iter().enumerate() {
        std::fs::write(
            dependent.root.join("osprey.toml"),
            format!(
                "[project]\nsource_roots = [\"src\", \"../{name}/src/lib.osp\"]\ndefault_namespace = \"live\"\nentry = \"src/main.osp\"\n"
            ),
        )?;
        let uri = dependent.write("main", &format!("fn main() = print(twice({n}))\n"))?;
        checked_in_turn(&cache, &[&uri, &lib])?;
        let (analyses, parsed) = cache.retained();
        assert!(
            analyses <= 5 && parsed <= 6,
            "after {n}: {analyses} analyses, {parsed} files pinned"
        );
    }
    Ok(())
}

#[test]
fn nested_projects_do_not_share_the_first_sources_cache_slot(
) -> Result<(), Box<dyn std::error::Error>> {
    for relative in ["src/aaa", "nested"] {
        nested_project_cache(relative)?;
    }
    Ok(())
}

fn nested_project_cache(relative: &str) -> Result<(), Box<dyn std::error::Error>> {
    let outer = crate::test_support::ProjectFixture::new("osp")?;
    let entry = outer.write("main", "fn main() = print(\"outer\")\n")?;
    let nested = outer.root.join(relative);
    std::fs::create_dir_all(nested.join("src"))?;
    std::fs::write(
        nested.join("osprey.toml"),
        "[project]\nsource_roots = [\"src\"]\ndefault_namespace = \"nested\"\nentry = \"src/helper.osp\"\n",
    )?;
    let helper = nested.join("src/helper.osp");
    std::fs::write(&helper, "fn helper(x) = x\n")?;
    let uri = lspkit_server::uri::path_to_uri(&helper)?;
    let cache = ProjectCache::default();
    checked_in_turn(&cache, &[&entry, &uri, &entry, &uri])?;
    assert_eq!(cache.analyses(), 2);
    assert_eq!(cache.parses(), 2);
    Ok(())
}

/// A type fixed only by ANOTHER file of the project reaches hover: the
/// editor answers from the assembled project, as the compiler does, and
/// not from the open file alone, which cannot see `ui::LineTo` and so
/// showed every type it constrains as a hole (#391).
/// Implements [LSP-HOVER-PROJECT].
#[test]
fn hover_infers_from_the_whole_project() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = crate::test_support::ProjectFixture::new("ospml")?;
    let _ui = fixture.write("ui", "namespace ui\n\ntype PathStep =\n    LineTo\n        toX : float\n        toY : float\n    Close\n")?;
    let _main = fixture.write(
        "main",
        "main () = print \"${listLength (painting::Logo::steps ())}\"\n",
    )?;
    let logo = "namespace painting\n\nmodule Logo\n    segment row = match row\n        [x, y, ..._rest] => ui::LineTo(toX = x, toY = y)\n        _ => ui::Close\n\n    export steps () =\n        first = [1.0, 2.0]\n        mapList [first] segment\n";
    let uri = fixture.write("logo", logo)?;
    for (line, needle, present) in [
        (4, "x, y", "x : float"),
        (4, "y, ...", "y : float"),
        (4, "_rest", "_rest : List<float>"),
        (4, "x, toY", "x : float"),
        (4, "y)", "y : float"),
        (3, "row =", "row : List<float>"),
        (3, "segment", "List<float> -> ui::PathStep"),
        (8, "first", "first : List<float>"),
    ] {
        let col = crate::test_support::col_of(logo, line, needle);
        let row = u32::try_from(line)?;
        let md =
            crate::test_support::hover(logo, &uri, row, col, lspkit::vfs::PositionEncoding::Utf16)
                .ok_or_else(|| format!("no hover for `{needle}` on line {line}"))?;
        crate::testkit::contents(&md, &[present, "```osprey-ml"], &["_ ->", ": _", "__osp"]);
    }
    // Signature help and completion display the same types, so they
    // answer from the same project.
    let enc = lspkit::vfs::PositionEncoding::Utf16;
    let at = crate::test_support::col_of(logo, 9, "segment");
    let help = crate::test_support::signature_help(logo, &uri, 9, at, enc)
        .ok_or("no signature help for `segment`")?;
    crate::testkit::contents(
        &help.label,
        &["List<float> -> ui::PathStep"],
        &["_", "__osp"],
    );
    let items = crate::test_support::completion(logo, &uri, 9, at, enc);
    let segment = items
        .iter()
        .find(|item| item.label.ends_with("segment"))
        .ok_or("no completion for `segment`")?;
    let detail = format!("{:?}", segment.detail);
    crate::testkit::contents(&detail, &["List<float>", "PathStep"], &["__osp"]);
    Ok(())
}

/// `count` functions whose written types inference finds again.
fn annotated(prefix: &str, count: usize) -> String {
    let written = (0..count).map(|n| format!("fn {prefix}{n}(x: int) -> int = x * 2 + {n}\n"));
    written.collect::<Vec<_>>().concat()
}

type Annotated = (
    Arc<super::Checked>,
    [PathBuf; 2],
    crate::test_support::ProjectFixture,
);

/// A project of two annotated files, `main` with `size` functions, checked:
/// its assembly's answers for `main` and `other` under `prove`.
fn annotated_project(size: usize) -> Result<Annotated, Box<dyn std::error::Error>> {
    let fixture = crate::test_support::ProjectFixture::new("osp")?;
    let main = fixture.write("main", &annotated("m", size))?;
    let other = fixture.write("other", &annotated("o", 3))?;
    let cache = ProjectCache::default();
    let sources = cache
        .sources(&main, None, None)
        .ok_or("missing project")?
        .map_err(|errors| format!("{errors:?}"))?;
    let checked = cache.checked(&sources.root, &sources.config, &sources.files);
    let path = |uri: &str| crate::workspace::file_path(uri).ok_or("a file path");
    Ok((checked, [path(&main)?, path(&other)?], fixture))
}

/// What `file` of the checked project is owed, how many annotations were found
/// redundant, and how many proofs that took.
fn asked(
    checked: &super::Checked,
    file: &Path,
    prove: super::Prove<'_>,
) -> Result<(bool, usize, usize), Box<dyn std::error::Error>> {
    let project = checked.assembled.as_ref().map_err(|e| format!("{e:?}"))?;
    let before = super::proof::SEARCHES.get();
    let warnings = checked.warnings_in(project, file, prove);
    let searches = super::proof::SEARCHES.get() - before;
    Ok((warnings.owed, warnings.redundant.len(), searches))
}

/// The proof infers the whole program once for each trial. It once ran inside
/// every check of a project with an open file, for all its files, and kept two
/// cores busy for minutes after each change (#1030). Implements [LSP-PROOF-IDLE].
#[test]
fn a_check_of_a_large_project_owes_its_proof_and_each_file_buys_only_its_own(
) -> Result<(), Box<dyn std::error::Error>> {
    use super::Prove;
    let (checked, [main, other], _fixture) = annotated_project(600)?;
    let (stopped, ended) = (Prove::Until(&|| true), Prove::Until(&|| false));
    let ask = |file: &_, prove| asked(&checked, file, prove);
    assert_eq!(ask(&other, Prove::No)?, (false, 0, 0), "a closed file");
    assert_eq!(ask(&other, Prove::Quick)?, (true, 0, 0), "nobody waits");
    assert_eq!(ask(&other, stopped)?, (true, 0, 1), "a stop says nothing");
    assert_eq!(ask(&other, Prove::Quick)?, (true, 0, 0), "and is not kept");
    // `other` has a parameter and a return type in each of its 3 functions.
    assert_eq!(ask(&other, ended)?, (false, 6, 1), "not main's");
    assert_eq!(ask(&other, Prove::Quick)?, (false, 6, 0), "the end is kept");
    assert_eq!(ask(&other, stopped)?, (false, 6, 0), "whoever asks");
    assert_eq!(ask(&main, Prove::Quick)?, (true, 0, 0), "main's is its own");
    Ok(())
}

#[test]
fn a_small_project_is_proved_with_its_check() -> Result<(), Box<dyn std::error::Error>> {
    use super::Prove;
    let (checked, [main, _other], _fixture) = annotated_project(4)?;
    let project = checked.assembled.as_ref().map_err(|e| format!("{e:?}"))?;
    let warnings = checked.warnings_in(project, &main, Prove::Quick);
    assert_eq!((warnings.owed, warnings.redundant.len()), (false, 8));
    Ok(())
}

/// The project of the file at `path`, as one load of it answers.
fn load(cache: &ProjectCache, path: &Path) -> crate::project_sources::Sources {
    let uri = crate::workspace::uri_of(path).expect("a file URI");
    match cache.sources(&uri, None, None) {
        Some(Ok(sources)) => sources,
        other => panic!("the temporary project must load: {other:?}"),
    }
}

/// A sweep loads a project once for each of its files. Every load holds the one
/// parsed tree of an unchanged file, never a copy, and an edit replaces the
/// edited file's alone (#1030).
#[test]
fn every_load_of_a_project_shares_the_trees_of_its_unchanged_files() {
    let root = project("shared-trees", "shared");
    let (cache, main) = (ProjectCache::default(), root.join("src/main.ospml"));
    let (first, second) = (load(&cache, &main), load(&cache, &main));
    assert_eq!(first.files.len(), 2);
    for (one, two) in first.files.iter().zip(&second.files) {
        assert!(Arc::ptr_eq(one, two), "{:?} was copied", one.path);
    }
    std::fs::write(&main, "main () = print \"two\"\n").expect("edit main");
    let edited = load(&cache, &main);
    for (old, new) in first.files.iter().zip(&edited.files) {
        assert_eq!(Arc::ptr_eq(old, new), old.path != main, "{:?}", old.path);
    }
    drop(std::fs::remove_dir_all(&root));
}

/// A view shares the trees of the load it shows: its own file's and siblings'.
#[test]
fn a_view_shares_the_trees_of_its_project() {
    let root = project("shared-view", "shared");
    let main = root.join("src/main.ospml");
    let sources = load(&ProjectCache::default(), &main);
    let view = sources.view(&crate::workspace::uri_of(&main).expect("a file URI"));
    let shared = |tree| sources.files.iter().any(|file| Arc::ptr_eq(file, tree));
    assert!(view.current.as_ref().is_some_and(shared));
    assert_eq!(view.siblings.len(), 1);
    assert!(view.siblings.iter().all(|sibling| shared(&sibling.file)));
    drop(std::fs::remove_dir_all(&root));
}

/// Hover/completion queries reuse the checked project's solved types instead of
/// running a second whole-program type and effect solve (#1030).
#[test]
fn hover_inferred_reuses_checked_program_without_rerunning_effect_check(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = project("hover-reuse", "hover");
    let (config, sources) = loaded(&root);
    let checked = ProjectCache::default().checked(&root, &config, &sources);
    let before = osprey_types::effect_check_count();
    let inferred = checked
        .inferred(&root.join("src/main.ospml"))
        .ok_or("inferred")?;
    let extra = osprey_types::effect_check_count() - before;
    let assembled = checked.assembled.as_ref().map_err(|e| format!("{e:?}"))?;
    drop(std::fs::remove_dir_all(&root));
    assert_eq!(extra, 0, "hover re-ran full effect analysis {extra} times");
    assert_eq!(assembled.program.statements.len(), 0);
    assert!(assembled.backend.is_none());
    assert!(inferred.types.functions.iter().next().is_some());
    Ok(())
}

/// The sweep hands each closed file over with its text, as the editor does an
/// open one. Each was then parsed and kept twice (#1030).
#[test]
fn a_closed_file_checked_with_its_own_text_is_parsed_once() {
    let root = project("parsed-once", "shared");
    let cache = ProjectCache::default();
    let files = ["src/main.ospml", "src/helper.ospml"].map(|name| root.join(name));
    for file in files.iter().chain(&files) {
        let text = std::fs::read_to_string(file).expect("a source");
        let uri = crate::workspace::uri_of(file).expect("a file URI");
        let sources = cache.sources(&uri, None, Some(&text));
        assert!(matches!(sources, Some(Ok(_))), "{sources:?}");
    }
    assert_eq!((cache.parses(), cache.retained().1), (2, 2));
    drop(std::fs::remove_dir_all(&root));
}

/// At rest, closed projects drop parsed syntax alongside their check (#1030).
#[test]
fn at_rest_closed_projects_release_parsed_sources_too() -> Result<(), Box<dyn std::error::Error>> {
    let projects = swept()?;
    let (edited, cache) = (projects.open.as_str(), ProjectCache::default());
    let closed: Vec<_> = projects.closed.iter().map(String::as_str).collect();
    cache.opened(edited, true);
    checked_in_turn(&cache, &[&[edited], closed.as_slice()].concat())?;
    cache.rest();
    assert_eq!(cache.retained(), (1, 1), "only the open project at rest");
    cache.opened(edited, false);
    checked_in_turn(&cache, &closed)?;
    cache.rest();
    assert_eq!(cache.retained(), (0, 0), "nothing pinned at rest");
    Ok(())
}
