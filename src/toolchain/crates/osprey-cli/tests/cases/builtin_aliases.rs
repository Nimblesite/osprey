//! What a second name for a builtin means, claim by claim [BUILTIN-VALUES]:
//! answers worked by hand, every flavor, faults, the sandbox and C callbacks.

use super::builtin_names::command;
use super::{finished, Scratch};

/// Calls whose answers follow from the builtin's own definition, worked by hand.
const KNOWN: [(&str, &str, &str); 24] = [
    ("abs", "-7", "7"),
    ("abs", "-2.5", "2.5"),
    ("max", "3, -4", "3"),
    ("min", "0.5, -0.5", "-0.5"),
    ("sqrt", "2.25", "1.5"),
    ("floor", "-1.5", "-2.0"),
    ("ceil", "-1.5", "-1.0"),
    ("sin", "0.0", "0.0"),
    ("cos", "0.0", "1.0"),
    ("tan", "0.0", "0.0"),
    ("length", "\"\"", "0"),
    ("length", "\"héllo\"", "6"),
    ("contains", "\"osprey\", \"spr\"", "true"),
    ("contains", "\"osprey\", \"x\"", "false"),
    ("startsWith", "\"osprey\", \"os\"", "true"),
    ("endsWith", "\"osprey\", \"os\"", "false"),
    ("trim", "\"  a b \"", "a b"),
    ("toUpperCase", "\"abc\"", "ABC"),
    ("toLowerCase", "\"ABC\"", "abc"),
    ("replace", "\"a-b-c\", \"-\", \"+\"", "Success(a+b+c)"),
    ("join", "[\"a\", \"b\", \"c\"], \", \"", "a, b, c"),
    ("listLength", "[4, 5, 6]", "3"),
    ("toString", "-12", "-12"),
    ("toString", "true", "true"),
];

#[test]
fn a_second_name_gives_the_answer_the_builtin_is_defined_to_give() {
    let scratch = Scratch::new("builtin_known");
    let calls = KNOWN.iter().enumerate();
    let source: Vec<_> = calls
        .clone()
        .map(|(at, (name, arguments, _))| {
            format!(
                "let first{at} = {name}\nlet second{at} = first{at}\n\
                 module Held{at} {{ export let kept = {name} }}\n\
                 fn inside{at}() {{\n    let local = {name}\n    local({arguments})\n}}\n\
                 print(\"{at} ${{first{at}({arguments})}}\")\n\
                 print(\"{at} ${{second{at}({arguments})}}\")\n\
                 print(\"{at} ${{Held{at}::kept({arguments})}}\")\n\
                 print(\"{at} ${{inside{at}()}}\")\n"
            )
        })
        .collect();
    let expected: Vec<_> = calls
        .map(|(at, (_, _, answer))| format!("{at} {answer}\n").repeat(4))
        .collect();
    let (source, expected) = (source.concat(), expected.concat());
    for memory in ["--memory=gc", "--memory=arc"] {
        let mut run = command(&scratch, "known.osp", &source, &["--run", memory]);
        let (code, stdout, stderr) = finished(&mut run);
        assert_eq!(code, Some(0), "{memory}: {stderr}");
        assert_eq!(stdout, expected, "{memory}");
        assert_eq!(stderr, "", "{memory}");
    }
}

/// The same program in each flavor, by its file extension: a second name, an
/// argument, a name inside a function, a record field and a list element.
const FLAVORS: [(&str, &str); 5] = [
    (
        "osp",
        "type Cut = { by: (string) -> string }\nfn twice(f) = f(\"hi\")\nfn cut() {\n    let trimmed = trim\n    trimmed(\" a \")\n}\n\
         let say = print\nsay(\"hi\")\ntwice(print)\nsay(cut())\nlet kept = Cut { by: trim }\nsay(kept.by(\" b \"))\n\
         match [trim] { [cut] => say(cut(\" c \")) _ => say(\"none\") }\n",
    ),
    (
        "ospml",
        "type Cut = Cut(by : string -> string)\nsay = print\nsay \"hi\"\ntwice f = f \"hi\"\ntwice print\ncut () =\n    trimmed = trim\n    trimmed \" a \"\nsay (cut ())\nkept = Cut(by = trim)\nsay (kept.by \" b \")\n\
         match [trim]\n    [cut] => say (cut \" c \")\n    _ => say \"none\"\n",
    ),
    (
        "py",
        "# osprey: flavor=python\nfrom typing import Callable\nclass Cut:\n    by: Callable[[str], str]\nsay = print\nsay(\"hi\")\ndef twice(f):\n    f(\"hi\")\ntwice(print)\ndef cut():\n    trimmed = trim\n    return trimmed(\" a \")\nsay(cut())\nkept = Cut(by=trim)\nsay(kept.by(\" b \"))\n\
         match [trim]:\n    case [cut]:\n        say(cut(\" c \"))\n    case _:\n        say(\"none\")\n",
    ),
    (
        "ts",
        "const say = print;\nsay(\"hi\");\nfunction twice(f: (text: string) => void): void { f(\"hi\"); }\ntwice(print);\nfunction cut(): string { const trimmed = trim; return trimmed(\" a \"); }\nsay(cut());\n\
         type Cut = { by: (text: string) => string };\nconst kept: Cut = { by: trim };\nsay(kept.by(\" b \"));\n\
         say(join(mapList([trim], cut => cut(\" c \")), \"\"));\n",
    ),
    (
        "dart",
        "class Cut { final String Function(String) by; Cut(this.by); }\nvoid twice(void Function(String) f) { f('hi'); }\nString cut() { final trimmed = trim; return trimmed(' a '); }\nvoid main() {\n  final say = print;\n  say('hi');\n  twice(print);\n  say(cut());\n  say(Cut(trim).by(' b '));\n  final kept = [trim];\n  say(kept[0](' c '));\n}\n",
    ),
];

#[test]
fn a_second_name_for_a_builtin_works_in_every_flavor() {
    let scratch = Scratch::new("builtin_flavors");
    for (extension, source) in FLAVORS {
        for memory in ["--memory=gc", "--memory=arc"] {
            let file = format!("named.{extension}");
            let mut run = command(&scratch, &file, source, &["--run", memory]);
            let (code, stdout, stderr) = finished(&mut run);
            assert_eq!(code, Some(0), "{extension} {memory}: {stderr}");
            assert_eq!(stdout, "hi\nhi\na\nb\nc\n", "{extension} {memory}");
        }
    }
}

#[test]
fn a_second_name_for_a_process_runs_it_and_its_callback() {
    let scratch = Scratch::new("builtin_process");
    let source = "let run = spawnProcess\nfn show(id, kind, text) = print(\"${kind} ${text}\")\n\
                  match run(\"echo hi\", show) {\n\
                  Success { value } => print(\"exit ${awaitProcess(value) ?: -999}\")\n\
                  Error { message } => print(message)\n}\n";
    let direct = source.replace("let run = spawnProcess\n", "");
    let direct = direct.replace("run(\"echo", "spawnProcess(\"echo");
    let answers = [source, &direct].map(|source| {
        ["--memory=gc", "--memory=arc"].map(|memory| {
            let mut run = command(&scratch, "run.osp", source, &["--run", memory]);
            let (code, stdout, stderr) = finished(&mut run);
            assert_eq!((code, stderr.as_str()), (Some(0), ""), "{memory}: {stdout}");
            assert_eq!(stdout.matches("hi").count(), 1, "{stdout}");
            assert!(stdout.ends_with("exit 0\n"), "{stdout}");
            stdout
        })
    });
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn a_second_name_keeps_the_builtins_faults_and_sandbox() {
    let scratch = Scratch::new("builtin_faults");
    let divide = "let divide = intDiv\nfn ratio(a, b) = divide(a, b)\n";
    let read = "let read = readFile\nmatch read(\"named.osp\") {\n    Success { value } => print(\"read\")\n    Error { message } => print(\"refused\")\n}\n";
    let direct = read
        .replace("let read = readFile\n", "")
        .replace("read(\"", "readFile(\"");
    let unhandled = format!("{divide}print(ratio(7, 0))\n");
    let mut run = command(&scratch, "named.osp", &unhandled, &["--run"]);
    let (code, stdout, stderr) = finished(&mut run);
    assert_eq!((code, stdout.as_str()), (Some(1), ""), "{stderr}");
    assert!(stderr.contains("Arith.divideByZero"), "{stderr}");
    let handled = format!("{divide}let make = List\nlet none = make()\nprint(listLength(listAppend(none, 1)))\nprint(try ratio(7, 2) ?: 0)\nprint(try ratio(7, 0) ?: -1)\n");
    let mut run = command(&scratch, "named.osp", &handled, &["--run"]);
    let (code, stdout, stderr) = finished(&mut run);
    assert_eq!((code, stdout.as_str()), (Some(0), "1\n3\n-1\n"), "{stderr}");
    for source in [read, &direct] {
        let mut run = command(&scratch, "named.osp", source, &["--run"]);
        let (code, stdout, stderr) = finished(&mut run);
        assert_eq!((code, stdout.as_str()), (Some(0), "read\n"), "{stderr}");
    }
    let refusals = [read, &direct].map(|source| {
        let mut run = command(&scratch, "named.osp", source, &["--run", "--no-fs"]);
        let (code, stdout, stderr) = finished(&mut run);
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{stderr}");
        assert!(stderr.contains("readFile"), "{stderr}");
        stderr
    });
    assert!(!refusals.concat().contains("cannot find"), "{refusals:?}");
}

/// What a program that calls an assertion prints when it runs no test.
const TALLY: &str = "1..0\n# tests=0 passed=0 failed=0 skipped=0\n";

/// [BUILTIN-VALUES]: what the program and the compiler say, for each claim
/// about where a second name stands for the builtin and where it does not.
const CLAIMS: [(&str, &str, i32, &str); 10] = [
    // Each use of a plain second name picks its own overload.
    ("let bigger = max\nprint(bigger(1, 2))\nprint(bigger(0.5, 1.5))\n", "2\n1.5\n", 0, ""),
    // A reassignable one is a value of one type.
    (
        "mut bigger = max\nprint(bigger(1, 2))\nprint(bigger(0.5, 1.5))\n",
        "",
        1,
        "named.osp:3:0: The types `int` and `float` do not match. Change one side so both have the same type.\n",
    ),
    // A parameter hides the name inside its function and nowhere else.
    (
        "let cut = trim\nfn f(cut) = cut(\" b \")\nprint(f(toUpperCase))\nprint(cut(\" a \"))\n",
        " B \na\n",
        0,
        "",
    ),
    // It checks its arguments as the builtin does, at the call.
    (
        "let cut = trim\nprint(cut(3))\n",
        "",
        1,
        "named.osp:2:0: The types `string` and `int` do not match. Change one side so both have the same type.\n",
    ),
    (
        "let cut = trim\nprint(cut(\"a\", \"b\"))\n",
        "",
        1,
        "named.osp:2:0: This call passes 2 arguments, but the function takes 1. Pass exactly 1.\n",
    ),
    // It reaches a builtin's own callback, and one read inside a function.
    (
        "let say = print\nfn f() = say(\"x\")\nlet k = f\nk()\nrange(0, 2) |> forEach(say)\nprint(mapList([\" a \"], trim))\n",
        "x\n0\n1\n[\"a\"]\n",
        0,
        "",
    ),
    // A name for a builtin with a C callback is checked at its uses alone.
    ("let run = spawnProcess\nprint(\"idle\")\n", "idle\n", 0, ""),
    // Held as a value, nothing shows that a callback it is given ends.
    (
        "let held = [spawnProcess]\nprint(\"x\")\n",
        "",
        1,
        "named.osp:1:0: The C callback may run forever: Osprey cannot prove that the code it calls terminates. Move that work out of it, or call only code that terminates (an `extern` declared `![]`).\n",
    ),
    // What the literal in the call decides is still read through the name.
    ("let all = expectAll\nall([1 < 2, 2 < 3])\n", TALLY, 0, ""),
    (
        "let all = expectAll\nlet every = all\ntest(\"sums\", fn() => every([1 + 1 == 2, 1 + 1 == 3]))\n",
        "# expect failed: expected true, got false\nnot ok 1 - sums\n1..1\n# tests=1 passed=0 failed=1 skipped=0\n",
        1,
        "",
    ),
];

#[test]
fn a_second_name_stands_for_the_builtin_exactly_where_the_spec_says() {
    let scratch = Scratch::new("builtin_claims");
    for (source, stdout, code, message) in CLAIMS {
        for memory in ["--memory=gc", "--memory=arc"] {
            let mut run = command(&scratch, "named.osp", source, &["--run", memory]);
            let (exit, printed, said) = finished(&mut run);
            let said = said.replace(&format!("{}/", scratch.0.display()), "");
            assert_eq!(
                (exit, printed.as_str(), said.as_str()),
                (Some(code), stdout, message),
                "{memory}: {source}"
            );
        }
    }
}
