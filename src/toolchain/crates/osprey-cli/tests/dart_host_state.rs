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

#[test]
fn every_host_entry_sees_the_dart_state_the_entries_before_it_wrote() -> std::io::Result<()> {
    let dir = launcher::repo_root().join(format!("target/dart-host-state/{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    write_file::write(&dir.join("osprey.toml"), MANIFEST);
    write_file::write(&dir.join("lib.dart"), LIBRARY);
    write_file::write(&dir.join("main.ospml"), ENTRY);
    // Under `--debug` the lowering's synthetic columns must stay out of the DWARF, whose columns
    // end at 65535: LLVM refuses the whole program otherwise. [DEBUGGER-BUILD]
    for (memory, debug) in [
        ("gc", ""),
        ("arc", ""),
        ("gc", "--debug"),
        ("arc", "--debug"),
    ] {
        let mut command = launcher::osprey();
        let _ = command
            .arg(&dir)
            .args(["--run", "--quiet", &format!("--memory={memory}")])
            .args((!debug.is_empty()).then_some(debug));
        runtime_output::runtime_environment(&mut command, memory);
        runtime_output::assert_run(
            &command.output()?,
            "1 a 5\n2 a,b 12\n3 a,b,c 10\n",
            "host-state",
            memory,
        );
    }
    std::fs::remove_dir_all(&dir)
}
