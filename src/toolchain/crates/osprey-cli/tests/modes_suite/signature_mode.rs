//! `osprey <file> --signature` prints the ML export signature of a module as
//! an importing checker receives it ([TYPES-DISCIPLINE-PROTOCOL]): exported
//! functions only, type variables renumbered, and the text parses as ML.

#![expect(
    clippy::expect_used,
    reason = "test assertions: a failed scratch write is a test failure, not a production panic"
)]

use super::answer::answer;
use super::testkit;

use std::path::PathBuf;
use std::process::Command;

const MODULE: &str = "namespace demo

module Nat
    export label x = \"n=${toString x}\"
    export same x = x
    export twice (x, y) = x + y
    hidden x = x
";

const SIGNATURE: &str = "signature Nat
    label<t0> : (t0) -> string
    same<t0> : (t0) -> t0
    twice : (int, int) -> int
";

fn scratch(name: &str, text: &str) -> PathBuf {
    let dir = testkit::scratch_dir(&format!("signature_{name}")).expect("scratch dir");
    let path = dir.join("nat.ospml");
    std::fs::write(&path, text).expect("write module");
    path
}

fn signature_of(path: &PathBuf) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(path)
        .arg("--signature")
        .output()
        .expect("run osprey");
    answer(&output)
}

#[test]
fn signature_mode_prints_exported_functions_with_renumbered_type_variables() {
    let path = scratch("ok", MODULE);
    let (code, stdout, stderr) = signature_of(&path);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, SIGNATURE);
    let parsed = osprey_syntax::parse_program_with_flavor(&stdout, osprey_syntax::Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "signature does not parse: {:?}",
        parsed.errors
    );
    drop(std::fs::remove_dir_all(path.parent().expect("dir")));
}

const SHAPES: &str = "namespace demo

module Nat
    export type Box =
        width : int
        height : int
    export origin = 0
    export apply f x = f x
    export compose (f, g, x) = f (g x)
    export area b = b.width * b.height
    export count xs = listLength xs
    export pairUp (a, b) = [a, b]
    export point n = { x = n, y = [n] }
    export square n = Box (width = n, height = n)
    hidden x = x

module Text
    export shout s = s + \"!\"
";

const SHAPES_SIGNATURE: &str = "signature Nat
    apply<t0, t1> : ((t0) -> t1) -> (t0) -> t1
    compose<t0, t1, t2> : ((t0) -> t1, (t2) -> t0, t2) -> t1
    area<t0> : (t0) -> int
    count<t0> : (List<t0>) -> int
    pairUp<t0> : (t0, t0) -> List<t0>
    square : (int) -> Box
signature Text
    shout : (string) -> string
";

/// Every shape a type variable hides in is renumbered from `t0` per export:
/// function arguments and results and list elements. A type export, a value
/// export and a function whose type holds a structural record (which ML
/// cannot spell) are left out, so the text still parses as ML; each module
/// gets its own block.
#[test]
fn signature_mode_renumbers_variables_inside_functions_lists_and_records_per_module() {
    let path = scratch("shapes", SHAPES);
    let (code, stdout, stderr) = signature_of(&path);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, SHAPES_SIGNATURE);
    assert!(
        !stdout.contains("origin"),
        "a value export is not a function"
    );
    assert!(!stdout.contains("Box :"), "a type export is not a function");
    assert!(
        !stdout.contains("hidden"),
        "an unexported function stays out"
    );
    assert!(
        !stdout.contains("point"),
        "an anonymous structural record result has no ML spelling"
    );
    // [TYPES-DISCIPLINE-SIGNED] (#1017): a named record type has an ML
    // spelling and must render so compiler-signed modules returning records
    // remain signable.
    assert!(
        stdout.contains("square : (int) -> Box"),
        "a named record result renders its declared type name"
    );
    assert!(
        !stdout.contains('{'),
        "no structural record reaches the signature"
    );
    assert_eq!(
        stdout.matches("signature ").count(),
        2,
        "one block per module"
    );
    let parsed = osprey_syntax::parse_program_with_flavor(&stdout, osprey_syntax::Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "signature does not parse: {:?}",
        parsed.errors
    );
    drop(std::fs::remove_dir_all(path.parent().expect("dir")));
}

#[test]
fn signature_mode_reports_a_module_that_does_not_infer() {
    let path = scratch(
        "bad",
        "namespace demo\n\nmodule Nat\n    export broken () = listLength 1\n",
    );
    let (code, stdout, stderr) = signature_of(&path);
    assert_eq!(code, Some(1), "stdout: {stdout}");
    assert_eq!(stdout, "");
    assert!(
        stderr.contains("could not be inferred"),
        "unexpected diagnostic: {stderr}"
    );
    drop(std::fs::remove_dir_all(path.parent().expect("dir")));
}

const NAMED: &str = "namespace trial

type Box t =
    held : t
    count : int

type Light = Red | Green

module Mid
    export type Dial = Low | High
    export word (s : string) = Box(held = s, count = 1)
    export held x = Box(held = x, count = 2)
    export many (n : int) = [Box(held = [n], count = 1)]
    export next (l : Light) = match l
        Red => Green
        Green => Red
    export ask (f : Light -> int) = f Red
    export turn (d : Dial) = match d
        Low => Green
        High => Red
";

const NAMED_SIGNATURE: &str = "signature Mid
    word : (string) -> Box<string>
    held<t0> : (t0) -> Box<t0>
    many : (int) -> List<Box<List<int>>>
    next : (Light) -> Light
    ask : ((Light) -> int) -> int
    turn : (Dial) -> Light
";

/// [TYPES-DISCIPLINE-PROTOCOL] A union and a generic record are written as the source names them, wherever in a type they
/// stand, as a plain record is. A checker knows no internal name.
#[test]
fn signature_mode_names_unions_and_generic_records_as_the_source_does() {
    let path = scratch("named", NAMED);
    let (code, stdout, stderr) = signature_of(&path);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, NAMED_SIGNATURE);
    let parsed = osprey_syntax::parse_program_with_flavor(&stdout, osprey_syntax::Flavor::Ml);
    assert!(
        parsed.errors.is_empty(),
        "signature does not parse: {:?}",
        parsed.errors
    );
    drop(std::fs::remove_dir_all(path.parent().expect("dir")));
}
