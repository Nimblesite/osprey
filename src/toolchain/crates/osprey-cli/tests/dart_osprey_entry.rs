//! #703: a project whose entry is an Osprey file and whose Dart library holds a
//! class with mutable state. The entry's `main` runs under every class store,
//! as a Dart `main` does, and keeps its own result; what an uncaught Dart
//! exception means is the entry's decision, made with one `DartThrow` handler.
//! A host boundary that is not `main` runs its Dart work under `dartRun`.
//! Implements [FLAVOR-DART-CELLS] and [FLAVOR-DART-ENTRY].

#[path = "common/launcher.rs"]
mod launcher;
#[path = "common/runtime_output.rs"]
mod runtime_output;
#[path = "common/write_file.rs"]
mod write_file;

use std::path::{Path, PathBuf};

const MANIFEST: &str = "[project]
name = \"osprey_entry\"
source_roots = [\".\"]
dart_sources = [\"lib.dart\"]
default_namespace = \"app\"
entry = \"main.ospml\"
[modules]
allow_wildcard_imports = true
";

const LIBRARY: &str = "// osprey: namespace=ui
// osprey: module=Widgets
class TabController {
  int _index = 0;
  int get index => _index;
  set index(int value) {
    _index = value;
  }
}

class TabBar {
  final TabController? controller;
  final void Function() onTap;
  const TabBar({this.controller, required this.onTap});
}

int press(TabBar bar) {
  bar.onTap();
  return 7;
}

TabBar plain() => TabBar(onTap: () {});

int pickTab(int tab) {
  final c = TabController();
  final bar = TabBar(controller: c, onTap: () {
    c.index = c.index + tab;
  });
  bar.onTap();
  bar.onTap();
  return c.index + (bar.controller?.index ?? -100);
}

int? maybe(int value) => value > 0 ? value : null;

int element(int i) {
  try {
    return [10, 20, 30][i];
  } catch (_) {
    return -2;
  }
}

int sized(int n) {
  final base = n * 0;
  try {
    var total = n;
    total = total + n;
    if (n > 5) {
      throw ArgumentError('big');
    } else {
      return total * 2;
    }
  } catch (e) {
    return base - n;
  }
}

int need(int? value) => value!;
";

const NEVER_ALLOCATES: &str = "namespace app

import ui::Widgets

report () =
    print (toString (Widgets::press (Widgets::plain ())))
    0

main () =
    handle dart_core::Errors::DartThrow
        raise _ => 1
    report ()
";

const MUTATES: &str = "namespace app

import ui::Widgets

report () =
    print \"${Widgets::press (Widgets::plain ())} ${Widgets::pickTab 3} ${Widgets::pickTab 5}\"
    print (toString (Widgets::need (Widgets::maybe 9)))
    0

main () =
    handle dart_core::Errors::DartThrow
        raise _ => 1
    report ()
";

const THROWS: &str = "namespace app

import ui::Widgets

report () =
    print (toString (Widgets::pickTab 1))
    print (toString (Widgets::need (Widgets::maybe 0)))
    1

caught message =
    print \"caught ${message}\"
    0

main () =
    handle dart_core::Errors::DartThrow
        raise message => caught message
    report ()
";

const UNHANDLED: &str = "namespace app

import ui::Widgets

main () = Widgets::press (Widgets::plain ())
";

/// Every Dart call that can throw runs inside `guarded`'s handler, so `main`
/// itself needs none.
const INNER_HANDLED: &str = "namespace app

import ui::Widgets

guarded work =
    handle dart_core::Errors::DartThrow
        raise _ => -1
    work ()

main () =
    print \"${guarded (\\() => Widgets::pickTab 1)} ${guarded (\\() => Widgets::pickTab 3)}\"
    print (toString (guarded (\\() => Widgets::need (Widgets::maybe 0))))
    0
";

/// A library the host enters through `frame` and `missing`: each runs its
/// Dart work under `dartRun`.
const BOUNDARY: &str = "namespace app

import ui::Widgets

guarded work =
    handle dart_core::Errors::DartThrow
        raise _ => -1
    work ()

frame (tab : int) = dartRun (\\() => guarded (\\() => Widgets::pickTab tab))

missing (value : int) = dartRun (\\() => guarded (\\() => Widgets::need (Widgets::maybe value)))
";

const BOUNDARY_MAIN: &str = "
main () =
    print \"${frame 1} ${frame 3} ${missing 9} ${missing 0}\"
    0
";

fn project(name: &str, entry: &str) -> PathBuf {
    project_with(name, entry, MANIFEST)
}

fn project_with(name: &str, entry: &str, manifest: &str) -> PathBuf {
    let dir = launcher::repo_root().join(format!(
        "target/dart-osprey-entry/{}-{name}",
        std::process::id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    write_file::write(&dir.join("osprey.toml"), manifest);
    write_file::write(&dir.join("lib.dart"), LIBRARY);
    write_file::write(&dir.join("main.ospml"), entry);
    dir
}

fn run(dir: &Path, memory: &str) -> std::io::Result<std::process::Output> {
    let mut command = launcher::osprey();
    let _ = command
        .arg(dir)
        .args(["--run", "--quiet", &format!("--memory={memory}")]);
    runtime_output::runtime_environment(&mut command, memory);
    command.output()
}

/// Runs `entry` under GC and ARC: both exit 0 having printed `expected`.
fn assert_entry_prints(name: &str, entry: &str, expected: &str) -> std::io::Result<()> {
    let dir = project(name, entry);
    for memory in ["gc", "arc"] {
        runtime_output::assert_run(&run(&dir, memory)?, expected, name, memory);
    }
    std::fs::remove_dir_all(&dir)
}

#[test]
fn osprey_entry_runs_dart_code_that_never_allocates_the_mutable_class() -> std::io::Result<()> {
    assert_entry_prints("never-allocates", NEVER_ALLOCATES, "7\n")
}

#[test]
fn osprey_entry_allocates_and_mutates_dart_objects_through_callbacks() -> std::io::Result<()> {
    assert_entry_prints("mutates", MUTATES, "7 12 20\n9\n")
}

#[test]
fn many_stores_preserve_callbacks_and_entry_results() -> std::io::Result<()> {
    use std::fmt::Write as _;
    let manifest = MANIFEST.replace("entry = \"main.ospml\"\n", "");
    let entry = format!("{BOUNDARY}{BOUNDARY_MAIN}");
    let dir = project_with("many-stores", &entry, &manifest);
    write_file::write(&dir.join("extra.ospml"), SIBLING);
    write_file::write(&dir.join("notes.ospml"), MENTIONS);
    let mut library = LIBRARY.replace(
        "final c = TabController();",
        "final c = TabController();
  final a = Cell0(); final b = Cell25();
  a.value = tab; b.value = a.value;
  if (b.value != tab) return -100;",
    );
    for i in 0..26 {
        writeln!(library, "class Cell{i} {{ int value = 0; }}").map_err(std::io::Error::other)?;
    }
    write_file::write(&dir.join("lib.dart"), &library);
    for memory in ["gc", "arc"] {
        runtime_output::assert_run(&run(&dir, memory)?, "4 12 9 -1\n", "many-stores", memory);
    }
    std::fs::remove_dir_all(&dir)
}

#[test]
fn osprey_entry_decides_what_an_uncaught_dart_exception_means() -> std::io::Result<()> {
    assert_entry_prints(
        "throws",
        THROWS,
        "4\ncaught Null check operator used on a null value\n",
    )
}

#[test]
fn osprey_entry_without_a_dart_throw_handler_is_told_to_add_only_that_one() -> std::io::Result<()> {
    let dir = project("unhandled", UNHANDLED);
    let output = run(&dir, "gc")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "must not build: {stderr}");
    assert!(
        stderr.contains("Nothing handles `dart_core::Errors::DartThrow.raise` at program entry"),
        "{stderr}"
    );
    assert!(!stderr.contains("TabController_Store"), "{stderr}");
    std::fs::remove_dir_all(&dir)
}

/// A manifest that names no `entry`: the source that declares `main` is found.
#[test]
fn osprey_entry_is_found_when_the_manifest_names_none() -> std::io::Result<()> {
    let manifest = MANIFEST.replace("entry = \"main.ospml\"\n", "");
    assert!(!manifest.contains("entry ="), "{manifest}");
    let dir = project_with("no-entry", MUTATES, &manifest);
    for memory in ["gc", "arc"] {
        runtime_output::assert_run(&run(&dir, memory)?, "7 12 20\n9\n", "no-entry", memory);
    }
    std::fs::remove_dir_all(&dir)
}

/// #703: a store runner performs nothing of its own, so an entry whose Dart
/// calls are all guarded deeper down needs no `DartThrow` handler in `main`.
#[test]
fn osprey_entry_needs_no_dart_throw_handler_when_every_dart_call_is_guarded() -> std::io::Result<()>
{
    assert_entry_prints("inner-handled", INNER_HANDLED, "4 12\n-1\n")
}

/// #747: a tail `try` whose body and catch-all clause both return discharges
/// `DartThrow` itself, so an Osprey entry calls it with no handler.
const TAIL_TRY: &str = "namespace app

import ui::Widgets

main () =
    print \"${Widgets::element 0} ${Widgets::element 2} ${Widgets::element 3} ${Widgets::element (0 - 1)}\"
    print \"${Widgets::sized 3} ${Widgets::sized 5} ${Widgets::sized 6} ${Widgets::sized 40}\"
    0
";

#[test]
fn osprey_entry_calls_a_dart_catch_all_without_a_handler() -> std::io::Result<()> {
    assert_entry_prints("tail-try", TAIL_TRY, "10 30 -2 -2\n12 20 -6 -40\n")
}

fn check_library(dir: &Path) -> std::io::Result<(bool, String)> {
    let output = launcher::osprey()
        .arg(dir)
        .args(["--check", "--target=macos"])
        .output()?;
    let text = [output.stdout, output.stderr].concat();
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    ))
}

/// #703: a C export runs its Dart work under `dartRun`, which names no class,
/// so a class that gains mutable state breaks no host. Without it the export
/// is refused by the store's name and nothing else.
#[test]
fn library_exports_run_dart_work_under_dart_run() -> std::io::Result<()> {
    let dir = project("boundary", BOUNDARY);
    let (ok, text) = check_library(&dir)?;
    assert!(ok, "{text}");
    assert!(text.contains("ok ("), "{text}");
    std::fs::remove_dir_all(&dir)?;

    let bare = format!(
        "{}\nplain work = work ()\n",
        BOUNDARY.replace("dartRun", "plain")
    );
    assert!(!bare.contains("dartRun"), "{bare}");
    let dir = project("boundary-bare", &bare);
    let (ok, text) = check_library(&dir)?;
    assert!(!ok, "{text}");
    for operation in ["alloc", "read", "write"] {
        assert!(
            text.contains(&format!("`ui::Widgets::TabController_Store.{operation}`")),
            "{text}"
        );
    }
    assert!(text.contains("at library export `app::frame`"), "{text}");
    assert!(!text.contains("library export `app::missing`"), "{text}");
    assert!(!text.contains("DartThrow"), "{text}");
    std::fs::remove_dir_all(&dir)?;

    let entry = format!("{BOUNDARY}{BOUNDARY_MAIN}");
    assert_entry_prints("boundary-run", &entry, "4 12 9 -1\n")
}

/// A second source of the entry's namespace: its own export under `dartRun`.
const SIBLING: &str = "namespace app

import ui::Widgets

second (tab : int) = dartRun (\\() => guarded (\\() => Widgets::pickTab tab))
";

/// A source that only talks about `dartRun`, in a comment and in a string.
const MENTIONS: &str = "namespace app

// main uses dartRun at its boundary.
label () = \"dartRun\"
";

/// The boundary inside a module of the namespace.
const IN_MODULE: &str = "namespace app

import ui::Widgets

module Host
    guarded work =
        handle dart_core::Errors::DartThrow
            raise _ => -1
        work ()

    export frame (tab : int) = dartRun (\\() => guarded (\\() => Widgets::pickTab tab))

main () =
    print \"${Host::frame 1} ${Host::frame 3}\"
    0
";

/// A source with no `namespace` line, so it lands in the manifest's default
/// one, `app`, beside the sources that name it.
const UNNAMED: &str = "import ui::Widgets

third (tab : int) = dartRun (\\() => Widgets::pickTab tab)
";

/// Another namespace: its module declares a `dartRun` of its own, and its
/// namespace-level code calls the compiler's.
const OTHER_NAMESPACE: &str = "namespace other

import ui::Widgets

fourth (tab : int) = dartRun (\\() => Widgets::pickTab tab) + Own::dartRun 1

module Own
    export dartRun x = x * 1000
";

fn assert_library_ok(dir: &Path) -> std::io::Result<()> {
    let (ok, text) = check_library(dir)?;
    assert!(ok, "{text}");
    assert!(text.contains("ok ("), "{text}");
    assert!(!text.contains("duplicate declaration"), "{text}");
    Ok(())
}

/// #764: `dartRun` is declared once for a namespace, however many of its
/// sources call it; a source that only mentions the word gets nothing; and a
/// call inside a module of the namespace reaches it.
#[test]
fn dart_run_is_declared_once_per_namespace_and_reached_from_modules() -> std::io::Result<()> {
    let dir = project("boundary-siblings", BOUNDARY);
    write_file::write(&dir.join("extra.ospml"), SIBLING);
    write_file::write(&dir.join("notes.ospml"), MENTIONS);
    assert_library_ok(&dir)?;
    std::fs::remove_dir_all(&dir)?;

    let entry = format!("{BOUNDARY}{BOUNDARY_MAIN}");
    let dir = project("boundary-siblings-run", &entry);
    write_file::write(&dir.join("extra.ospml"), SIBLING);
    write_file::write(&dir.join("notes.ospml"), MENTIONS);
    write_file::write(&dir.join("unnamed.ospml"), UNNAMED);
    write_file::write(&dir.join("other.ospml"), OTHER_NAMESPACE);
    assert_library_ok(&dir)?;
    for memory in ["gc", "arc"] {
        runtime_output::assert_run(&run(&dir, memory)?, "4 12 9 -1\n", "siblings", memory);
    }
    std::fs::remove_dir_all(&dir)?;

    let dir = project("boundary-mentions-only", NEVER_ALLOCATES);
    write_file::write(&dir.join("notes.ospml"), MENTIONS);
    for memory in ["gc", "arc"] {
        runtime_output::assert_run(&run(&dir, memory)?, "7\n", "mentions", memory);
    }
    std::fs::remove_dir_all(&dir)?;

    assert_entry_prints("boundary-module", IN_MODULE, "4 12\n")
}

const DART_MAIN: &str = "// osprey: namespace=ui
// osprey: module=Main
import 'widgets.dart';

void run() {
  print(pickTab(2));
}
";

const DART_MAIN_MANIFEST: &str = "[project]
name = \"osprey_entry\"
source_roots = [\".\", \"lib\"]
dart_sources = [\"lib/widgets.dart\", \"lib/main.dart\"]
default_namespace = \"app\"
entry = \"lib/main.dart\"
[modules]
allow_wildcard_imports = true
";

const PACKAGE_CONFIG: &str =
    "{\"configVersion\":2,\"packages\":[{\"name\":\"ui\",\"rootUri\":\"../\",\"packageUri\":\"lib/\"}]}";

/// #764: when a Dart source is the entry, a source of another flavor still
/// gets a `dartRun` that installs the stores: its exports need no store.
#[test]
fn dart_run_installs_the_stores_when_the_entry_is_a_dart_source() -> std::io::Result<()> {
    let dir = launcher::repo_root().join(format!(
        "target/dart-osprey-entry/{}-dart-entry",
        std::process::id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    write_file::write(&dir.join("osprey.toml"), DART_MAIN_MANIFEST);
    write_file::write(&dir.join(".dart_tool/package_config.json"), PACKAGE_CONFIG);
    write_file::write(&dir.join("lib/widgets.dart"), LIBRARY);
    write_file::write(&dir.join("lib/main.dart"), DART_MAIN);
    write_file::write(&dir.join("host.ospml"), BOUNDARY);
    let output = launcher::osprey().arg(&dir).arg("--symbols").output()?;
    let symbols = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{symbols}");
    for export in ["app::frame", "app::missing", "app::dartRun"] {
        let named = format!("\"name\":\"{export}\"");
        let entry = symbols
            .split("{\"column\"")
            .find(|entry| entry.contains(&named));
        let entry = entry.unwrap_or_default();
        assert!(entry.contains(&named), "{export} is missing: {symbols}");
        assert!(!entry.contains("TabController_Store"), "{export}: {entry}");
    }
    std::fs::remove_dir_all(&dir)
}
