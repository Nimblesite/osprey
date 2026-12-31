//! A host enters a Dart library many times, as a page enters an application on each event: every
//! `dartRun` sees what the Dart code wrote in the calls before it, as Dart's top-level variables
//! and static fields live as long as the program. Implements [FLAVOR-DART-ENTRY] and
//! [FLAVOR-DART-STATIC-CELLS].

#[path = "common/launcher.rs"]
mod launcher;
#[path = "common/runtime_output.rs"]
mod runtime_output;
#[path = "common/write_file.rs"]
mod write_file;

const MANIFEST: &str = "[project]
name = \"dart_host_state\"
source_roots = [\".\"]
dart_sources = [\"lib.dart\"]
default_namespace = \"app\"
entry = \"main.ospml\"
[modules]
allow_wildcard_imports = true
";

/// A top-level counter, a lazily initialised list and a static field, each written by the call.
const LIBRARY: &str = "// osprey: namespace=ui
// osprey: module=Taps
int taps = 0;
List<String> seen = [];

class Totals {
  static int sum = 0;
}

String tap(String name, int amount) {
  taps = taps + 1;
  seen.add(name);
  Totals.sum = Totals.sum + amount;
  return '$taps ${seen.join(',')} ${Totals.sum}';
}
";

/// The host: each `tapped` is one entry, as a page's dispatcher is.
const ENTRY: &str = "namespace app

import ui::Taps

tapped (name, amount) = dartRun (\\() => Taps::tap (name, amount))

main () =
    print (tapped (\"a\", 5))
    print (tapped (\"b\", 7))
    print (tapped (\"c\", -2))
    0
";

/// Runs `entry` against `library` under each memory model, plain and with `--debug`: the lowering's
/// synthetic columns must stay out of the DWARF, whose columns end at 65535, as LLVM refuses the
/// whole program otherwise. [DEBUGGER-BUILD]
fn assert_prints(name: &str, library: &str, entry: &str, expected: &str) -> std::io::Result<()> {
    let dir = launcher::repo_root().join(format!("target/dart-{name}/{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    write_file::write(&dir.join("osprey.toml"), MANIFEST);
    write_file::write(&dir.join("lib.dart"), library);
    write_file::write(&dir.join("main.ospml"), entry);
    for memory in ["gc", "arc"] {
        for debug in [None, Some("--debug")] {
            let mut command = launcher::osprey();
            let _ = command.arg(&dir).args(["--run", "--quiet"]).args(debug);
            let _ = command.arg(format!("--memory={memory}"));
            runtime_output::runtime_environment(&mut command, memory);
            runtime_output::assert_run(&command.output()?, expected, name, memory);
        }
    }
    std::fs::remove_dir_all(&dir)
}

#[test]
fn every_host_entry_sees_the_dart_state_the_entries_before_it_wrote() -> std::io::Result<()> {
    assert_prints(
        "host-state",
        LIBRARY,
        ENTRY,
        "1 a 5\n2 a,b 12\n3 a,b,c 10\n",
    )
}

const STORE_LIBRARY: &str = "// osprey: namespace=ui
// osprey: module=Counters
class Counter {
  int count = 0;
  int bump(int by) {
    count = count + by;
    return count;
  }
}

final counter = Counter();

int step(int by) => counter.bump(by);

int steps = 0;

int spoil(int by) {
  steps = steps + 1;
  counter.bump(by);
  throw 'spoiled $steps';
}
";

const STORE_ENTRY: &str = "namespace app

import ui::Counters

stepped by = guarded (\\() => Counters::step by)

guarded work =
    handle dart_core::Errors::DartThrow
        raise msg =>
            print (\"THREW: ${msg}\")
            -1
    dartRun work

main () =
    a = stepped 5
    b = stepped 7
    c = stepped (-2)
    d = guarded (\\() => Counters::spoil 100)
    e = guarded (\\() => Counters::spoil 200)
    f = stepped 1
    print (\"${a} ${b} ${c} ${d} ${e} ${f}\")
    0
";

/// A top-level variable holding a mutable class instance keeps both its cell handle and its class
/// store between host entries, so the second `dartRun` never dereferences a dangling handle. A throw that leaves the work
/// keeps what it wrote before it, as Dart does.
/// Implements [FLAVOR-DART-KEPT-CELLS].
#[test]
fn mutable_class_instances_survive_between_host_entries() -> std::io::Result<()> {
    assert_prints(
        "host-store",
        STORE_LIBRARY,
        STORE_ENTRY,
        "THREW: spoiled 1\nTHREW: spoiled 2\n5 12 10 -1 -1 311\n",
    )
}
