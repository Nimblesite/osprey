//! [CORRECT-BY-CONSTRUCTION] A build script stops when a source is not there, is refused, or has nowhere to go, and says
//! which file it was: a build must never go on with the code of an earlier one.

use osprey_lean::{build_llvm, build_rust, build_trees, TreeStyle};
use std::process::Command;

const FOLD: &str = "../osprey-types/src/arithmetic/fold_math.lean";
const TYPES: &str = "../osprey-types/src/type_rules.lean";
const CURSOR: &str = "../osprey-codegen/src/list_cursor/cursor_math.lean";

/// Set for a run of this test binary that stands for a build script: what each target's error has to start with, behind
/// the name of the source or of the file it would become.
const STANDS_FOR_A_BUILD: &str = "OSPREY_LEAN_TEST_BUILD_ERRORS";

fn trees(source: &str) -> Result<(), String> {
    let style = TreeStyle {
        names: &[],
        public: &[],
        imports: &[],
    };
    build_trees(source, style)
}

type Build = fn(&str) -> Result<(), String>;

/// Each target, a source it can write, a source it refuses, and the file its own source becomes.
const TARGETS: [(Build, &str, &str, &str); 3] = [
    (build_rust, FOLD, TYPES, "fold_math.rs"),
    (build_llvm, CURSOR, FOLD, "cursor_math.rs"),
    (trees, TYPES, CURSOR, "type_rules.rs"),
];

#[test]
fn a_source_that_is_gone_or_refused_stops_the_build_and_is_named() {
    for (build, _, refused, _) in TARGETS {
        let gone = build("src/gone.lean").expect_err("no such file");
        assert!(gone.starts_with("src/gone.lean: "), "{gone}");
        let why = build(refused).expect_err("a source for another target");
        let place = why.strip_prefix(&format!("{refused}: ")).expect(&why);
        let line = place.split(':').next().and_then(|line| line.parse().ok());
        assert!(line.is_some_and(|line: usize| line > 0), "no line: {why}");
    }
}

#[test]
fn a_build_with_nowhere_to_write_stops_and_says_so() {
    if let Ok(unset) = std::env::var(STANDS_FOR_A_BUILD) {
        for (build, source, _, written) in TARGETS {
            let why = build(source).expect_err("there is nowhere to write");
            let wanted = if unset == "unset" { "OUT_DIR" } else { written };
            assert!(why.contains(&format!("{wanted}: ")), "{source}: {why}");
        }
        return;
    }
    let nowhere = std::env::temp_dir().join(format!("osprey-lean-gone-{}", std::process::id()));
    assert!(!nowhere.exists(), "{} is there", nowhere.display());
    for out in ["unset", "gone"] {
        let mut again = Command::new(std::env::current_exe().expect("this test"));
        let name = "a_build_with_nowhere_to_write_stops_and_says_so";
        let _ = again.args(["--exact", name, "--nocapture"]);
        let _ = again.env(STANDS_FOR_A_BUILD, out).env_remove("OUT_DIR");
        if out == "gone" {
            let _ = again.env("OUT_DIR", &nowhere);
        }
        let ran = again.output().expect("the test binary");
        let said = [ran.stdout, ran.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(ran.status.success() && said.contains("1 passed"), "{said}");
    }
    assert!(!nowhere.exists(), "a failed build made a folder");
}
