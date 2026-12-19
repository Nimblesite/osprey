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
