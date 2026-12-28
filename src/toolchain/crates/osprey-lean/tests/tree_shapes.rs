//! [MATH-CODE-TREE] Patterns, comparisons and walks that `trees.rs` does not hold. The generated Rust is built and run,
//! and every expected answer is worked out by hand from the Lean; what the target cannot say is refused.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{generate_trees, TreeStyle};
use std::process::Command;

fn generated(source: &str) -> Result<String, String> {
    let style = TreeStyle {
        names: &[],
        public: &[],
        imports: &[],
    };
    generate_trees("Case.lean", source, style).map_err(|refusal| refusal.to_string())
}

/// What `calls` print, one line each, when they call the Rust generated from `source`.
fn answers(name: &str, source: &str, calls: &[&str]) -> Vec<String> {
    let rust = generated(source).expect(source);
    let lines: Vec<String> = calls
        .iter()
        .map(|call| format!("    println!(\"{{:?}}\", {call});"))
        .collect();
    let lines = lines.join("\n");
    let program = format!("mod rules {{\n{rust}\n}}\nuse rules::*;\nfn main() {{\n{lines}\n}}\n");
    let dir = std::env::temp_dir().join(format!("osprey-lean-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let (file, bin) = (dir.join("main.rs"), dir.join("main"));
    std::fs::write(&file, &program).expect("the program");
    let mut rustc = Command::new("rustc");
    let _ = rustc.args(["--edition", "2021", "-Awarnings", "-o"]);
    let built = rustc.arg(&bin).arg(&file).output().expect("rustc");
    let told = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{told}\n{program}");
    let ran = Command::new(&bin).output().expect("the program runs");
    std::fs::remove_dir_all(&dir).expect("the scratch folder goes");
    assert!(ran.status.success(), "{program}");
    let said = String::from_utf8(ran.stdout).expect("text");
    said.lines().map(str::to_owned).collect()
}

#[test]
fn a_pattern_takes_several_items_off_a_list() {
    let source = "def ends (xs : List UInt32) : UInt32 := match xs with\n  | [] => 0\n  | x :: [] => x\n  | x :: y :: [] => if x == y then 7 else 8\n  | _ :: _ :: z :: _ => z\n\ndef whole (ids : List UInt32) : List UInt32 :=\n  let more := ids ++ [1]\n  match more with\n  | [] => []\n  | all => all\n";
    let calls = [
        "ends(&[])",
        "ends(&[5])",
        "ends(&[4, 4])",
        "ends(&[4, 5])",
        "ends(&[1, 2, 3])",
        "ends(&[1, 2, 9, 4])",
        "whole(&[])",
        "whole(&[3, 1])",
    ];
    let wanted = ["0", "5", "7", "8", "3", "9", "[1]", "[3, 1, 1]"];
    assert_eq!(answers("several", source, &calls), wanted);
}

/// A walk that may stop early asks its question about each item in turn, and leaves at the first that settles it.
#[test]
fn a_walk_leaves_at_the_item_that_settles_it() {
    let source = "def some_before (on : UInt32 → Bool) (stop : UInt32) (ids : List UInt32) : Bool := match ids with\n  | [] => false\n  | id :: rest => if id == stop then false else on id || some_before on stop rest\n\ndef all_before (on : UInt32 → Bool) (stop : UInt32) (ids : List UInt32) : Bool := match ids with\n  | [] => true\n  | id :: rest => if id == stop then true else on id && all_before on stop rest\n\ndef copied (ids : List UInt32) (on : Bool) : List UInt32 := match ids with\n  | [] => []\n  | id :: rest => (match on with | true => [] | false => []) ++ (id :: copied rest on)\n";
    // `on` is asked whether the item is over 5, and 0 is where the walk stops.
    let calls = [
        "some_before(0, &[], &mut |id| id > 5)",
        "some_before(0, &[1, 9, 0], &mut |id| id > 5)",
        "some_before(0, &[1, 0, 9], &mut |id| id > 5)",
        "some_before(0, &[1, 2], &mut |id| id > 5)",
        "all_before(0, &[], &mut |id| id > 5)",
        "all_before(0, &[7, 9], &mut |id| id > 5)",
        "all_before(0, &[7, 1, 0], &mut |id| id > 5)",
        "all_before(0, &[7, 0, 1], &mut |id| id > 5)",
        "{ let mut asked = 0; let _ = some_before(0, &[9, 9], &mut |id| { asked += 1; id > 5 }); asked }",
        "{ let mut asked = 0; let _ = all_before(0, &[1, 1], &mut |id| { asked += 1; id > 5 }); asked }",
        "copied(&[2, 1], true)",
        "copied(&[2, 1], false)",
    ];
    let wanted = [
        "false", "true", "false", "false", "true", "true", "false", "true", "1", "1", "[2, 1]",
        "[2, 1]",
    ];
    assert_eq!(answers("settles", source, &calls), wanted);
}

/// Either side of a comparison may be the one that says the type.
#[test]
fn a_comparison_takes_its_type_from_the_side_that_has_one() {
    let source = "def missing (x : Option UInt32) : Bool := none == x\n\ndef one (ids : List UInt32) : Bool := ([] ++ ids) == [1]\n\ndef one_or_none (ids : List UInt32) (on : Bool) : Bool := (if on then [] else ids) == [1]\n\ndef found (x : Option UInt32) (on : Bool) : Bool := (if on then none else x) == some 1\n";
    let calls = [
        "[missing(&None), missing(&Some(0))]",
        "[one(&[1]), one(&[]), one(&[1, 1])]",
        "[one_or_none(&[1], false), one_or_none(&[1], true), one_or_none(&[2], false)]",
        "[found(&Some(1), false), found(&Some(1), true), found(&Some(2), false), found(&None, false)]",
    ];
    let wanted = [
        "[true, false]",
        "[true, false, false]",
        "[true, false, false]",
        "[true, false, false, false]",
    ];
    assert_eq!(answers("sides", source, &calls), wanted);
}

#[test]
fn a_definition_without_parameters_is_called_where_it_is_named() {
    let source = "def base : List UInt32 := [1, 3]\n\ndef name : String := \"a\"\n\ndef ids (on : Bool) : List UInt32 := if on then base else [2]\n\ndef text (on : Bool) : String := if on then name else \"b\"\n";
    let calls = ["(ids(true), ids(false))", "(text(true), text(false))"];
    let wanted = ["([1, 3], [2])", "(\"a\", \"b\")"];
    assert_eq!(answers("constants", source, &calls), wanted);
}

#[test]
fn what_no_rust_pattern_or_type_can_say_is_refused() {
    for (source, why) in [
        (
            "def f (p : String × UInt32) : UInt32 := match p with | (\"a\", id) => id | _ => 0\n",
            "a pattern takes a text apart inside another value",
        ),
        (
            "def f (p : List UInt32 × UInt32) : UInt32 := match p with | ([], id) => id | _ => 0\n",
            "a pattern takes a list apart inside another value",
        ),
        (
            "def f (id : UInt32) : UInt32 := match id with\n  | [] => 0\n  | _ :: rest => f rest\n",
            "`[]` takes apart what is no list",
        ),
        (
            "def f (ids : List UInt32) : UInt32 := match ids with\n  | [] => 0\n  | id :: rest => id :: f rest\n",
            "`::` answers what is no list",
        ),
        (
            "def f (x : UInt32) : Bool := none == none\n",
            "a comparison does not say its type",
        ),
    ] {
        let refusal = generated(source).expect_err(source);
        assert!(refusal.contains(why), "no `{why}` in `{refusal}` for:\n{source}");
    }
}
