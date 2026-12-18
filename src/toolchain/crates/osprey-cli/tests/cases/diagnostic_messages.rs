//! The exact words a user reads for the commonest mistakes, written the same
//! way in every flavor: the real binary checks each program and the test
//! asserts the whole diagnostic line, its position and the exit code, then that
//! each flavor's wording is identical and follows the message format: a short
//! problem sentence naming the symbol, then a fix.
//! Implements [COMPILER-DIAGNOSTICS] and [COMPILER-RED-FAILS].

#![expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]

use std::path::PathBuf;

use super::{osprey, testkit};

/// The four flavors, in the order every [`Mistake`] lists its sources.
const FLAVORS: [&str; 4] = ["osp", "ospml", "py", "ts"];
const PY: &str = "# osprey: flavor=python\n";
const TS: &str = "// osprey: flavor=typescript\n";

/// The longest a diagnostic may be before it stops being short.
const MAX_MESSAGE: usize = 260;

/// One mistake written in every flavor, and the diagnostic each must produce.
struct Mistake {
    name: &'static str,
    /// Source per flavor, in [`FLAVORS`] order.
    sources: [String; 4],
    /// `line:column` per flavor, in [`FLAVORS`] order.
    positions: [&'static str; 4],
    message: &'static str,
    /// Warnings leave the program accepted; errors refuse it.
    warning: bool,
}

/// A directory of its own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        Self(testkit::scratch_dir(&format!("diagnostics_{name}")).expect("scratch directory"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// `osprey <file> --check` on `source`; the exit code and the output with the
/// scratch directory removed, so lines read `main.osp:2:0: …`.
fn check(scratch: &Scratch, flavor: &str, source: &str) -> (i32, String) {
    let file = scratch.0.join(format!("main.{flavor}"));
    std::fs::write(&file, source).expect("write fixture");
    let output = osprey()
        .arg(&file)
        .arg("--check")
        .output()
        .expect("run osprey");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (
        output.status.code().unwrap_or(-1),
        strip_scratch(&text, &scratch.0),
    )
}

fn strip_scratch(text: &str, root: &std::path::Path) -> String {
    let canonical = osprey_project::paths::canonical_or_given(root);
    let mut cleaned = text.replace("\r\n", "\n");
    for base in [root, canonical.as_path()] {
        for sep in [std::path::MAIN_SEPARATOR, '/'] {
            cleaned = cleaned.replace(&format!("{}{sep}", base.display()), "");
        }
    }
    cleaned
}

fn ml(source: &str) -> String {
    source.to_owned()
}

fn py(source: &str) -> String {
    format!("{PY}{source}")
}

fn ts(source: &str) -> String {
    format!("{TS}{source}")
}

fn type_mismatch() -> Mistake {
    Mistake {
        name: "type_mismatch",
        sources: [
            ml("let label: int = \"seven\"\nprint(\"${label}\")\n"),
            ml("label : int\nlabel = \"seven\"\nprint \"${label}\"\n"),
            py("label: int = \"seven\"\nprint(f\"{label}\")\n"),
            ts("const label: int = \"seven\";\nprint(`${label}`);\n"),
        ],
        positions: ["1:0", "2:0", "2:0", "2:6"],
        message: "In the binding `label`, the types `int` and `string` do not match. Change one side so both have the same type.",
        warning: false,
    }
}

fn unknown_name() -> Mistake {
    Mistake {
        name: "unknown_name",
        sources: [
            ml("print(missing)\n"),
            ml("print missing\n"),
            py("print(missing)\n"),
            ts("print(missing);\n"),
        ],
        positions: ["1:0", "1:0", "2:0", "2:0"],
        message: "`missing` is not defined here. Check its spelling, or define or import it before this line.",
        warning: false,
    }
}

fn wrong_argument_count() -> Mistake {
    Mistake {
        name: "wrong_argument_count",
        sources: [
            ml("fn shout(x: int, y: int) -> string = \"${x}${y}!\"\nprint(shout(1, 2, 3))\n"),
            ml("shout (x, y) = \"${x}${y}!\"\nprint (shout (1, 2, 3))\n"),
            py("def shout(x: int, y: int) -> str:\n    return f\"{x}{y}!\"\nprint(shout(1, 2, 3))\n"),
            ts("function shout(x: int, y: int): string {\n  return `${x}${y}!`;\n}\nprint(shout(1, 2, 3));\n"),
        ],
        positions: ["2:0", "2:0", "4:0", "5:0"],
        message: "This call passes 3 arguments, but the function takes 2. Pass exactly 2.",
        warning: false,
    }
}

fn not_a_function() -> Mistake {
    Mistake {
        name: "not_a_function",
        sources: [
            ml("let n = 3\nprint(\"${n(1)}\")\n"),
            ml("n = 3\nprint \"${n 1}\"\n"),
            py("n = 3\nprint(f\"{n(1)}\")\n"),
            ts("const n = 3;\nprint(`${n(1)}`);\n"),
        ],
        positions: ["2:0", "2:0", "3:0", "3:0"],
        message: "`int` is not a function, so it cannot be called. Call a function, or drop the call's arguments.",
        warning: false,
    }
}

fn unhandled_arithmetic() -> Mistake {
    Mistake {
        name: "unhandled_arithmetic",
        sources: [
            ml("fn big() -> int = 9223372036854775807\nprint(\"${big() + 1}\")\n"),
            ml("big () = 9223372036854775807\nprint \"${big () + 1}\"\n"),
            py("def big() -> int:\n    return 9223372036854775807\nprint(f\"{big() + 1}\")\n"),
            ts("function big(): int {\n  return 9223372036854775807;\n}\nprint(`${big() + 1}`);\n"),
        ],
        positions: ["2:0", "2:0", "4:0", "5:0"],
        message: "Nothing handles `Arith.overflow` at program entry. Wrap the arithmetic in `try` (or `attempt(() => ...)`) and handle the `Result`.",
        warning: false,
    }
}

fn unhandled_effect() -> Mistake {
    Mistake {
        name: "unhandled_effect",
        sources: [
            ml("effect Alarm {\n    ring: fn(int) -> Unit\n}\nperform Alarm.ring(1)\n"),
            ml("effect Alarm\n    ring : int => Unit\n\nperform Alarm.ring 1\n"),
            py("@effect\nclass Alarm:\n    def ring(times: int) -> None: ...\n\nperform(Alarm.ring(1))\n"),
            ts("interface Alarm extends Effect {\n  ring(times: int): void;\n}\nperform<Alarm>().ring(1);\n"),
        ],
        positions: ["4:0", "4:0", "6:0", "5:0"],
        message: "Nothing handles `Alarm.ring` at program entry. Put the code that performs it inside a handler for `Alarm` with an arm for `ring`.",
        warning: false,
    }
}

fn discarded_value() -> Mistake {
    Mistake {
        name: "discarded_value",
        sources: [
            ml("fn label(x: int) -> string = \"${x}\"\nlabel(4)\n"),
            ml("label x = \"${x}\"\nlabel 4\n"),
            py("def label(x: int) -> str:\n    return f\"{x}\"\nlabel(4)\n"),
            ts("function label(x: int): string {\n  return `${x}`;\n}\nlabel(4);\n"),
        ],
        positions: ["2:0", "2:0", "4:0", "5:0"],
        message: "This statement computes a value of type `string` and throws it away. Use the value, or remove the statement. Only if it must run for its side effects, write `let _ =` before it.",
        warning: false,
    }
}

fn unused_variable() -> Mistake {
    Mistake {
        name: "unused_variable",
        sources: [
            ml("fn main() -> Unit = {\n    let idle = 3\n    print(\"done\")\n}\n"),
            ml("main () =\n    idle = 3\n    print \"done\"\n"),
            py("def main() -> None:\n    idle = 3\n    print(\"done\")\n"),
            ts("function main(): void {\n  const idle = 3;\n  print(\"done\");\n}\n"),
        ],
        positions: ["2:4", "2:4", "3:4", "3:8"],
        message: "The variable `idle` is never used. Remove it.",
        warning: true,
    }
}

fn unused_parameter() -> Mistake {
    Mistake {
        name: "unused_parameter",
        sources: [
            ml("fn greet(spare: int) -> string = \"hi\"\nprint(greet(1))\n"),
            ml("greet spare = \"hi\"\nprint (greet 1)\n"),
            py("def greet(spare: int) -> str:\n    return \"hi\"\nprint(greet(1))\n"),
            ts("function greet(spare: int): string {\n  return \"hi\";\n}\nprint(greet(1));\n"),
        ],
        positions: ["1:3", "1:0", "2:0", "2:0"],
        message: "The parameter `spare` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_spare`.",
        warning: true,
    }
}

fn unknown_variant_field() -> Mistake {
    Mistake {
        name: "unknown_variant_field",
        sources: [
            ml("type Signal = Replied | Failed { error: string }\nfn why(signal: Signal) -> string = match signal {\n    Replied => \"ok\"\n    Failed { message } => message\n}\nprint(why(Failed { error: \"x\" }))\n"),
            ml("type Signal = Replied | Failed(error : string)\nwhy signal = match signal\n    Replied => \"ok\"\n    Failed(message = message) => message\nprint (why (Failed(error = \"x\")))\n"),
            py("@union\nclass Signal:\n    class Replied:\n        pass\n    class Failed:\n        error: str\ndef why(signal: Signal) -> str:\n    match signal:\n        case Replied():\n            return \"ok\"\n        case Failed(message=message):\n            return message\nprint(why(Failed(error=\"x\")))\n"),
            ts("type Signal = { readonly kind: \"replied\" } | { readonly kind: \"failed\"; readonly error: string };\nfunction why(signal: Signal): string {\n  switch (signal.kind) {\n    case \"replied\":\n      return \"ok\";\n    case \"failed\":\n      return signal.message;\n  }\n}\nprint(why({ kind: \"failed\", error: \"x\" } satisfies Signal));\n"),
        ],
        positions: ["4:4", "4:4", "12:8", "7:4"],
        message: "`Failed` has no field `message`. Use one of its fields: `error`.",
        warning: false,
    }
}

/// `min` and `max` take exactly two values in every flavor; the message names
/// the two-argument form and how to compare more ([BUILTIN-MIN-MAX-TYPE]).
fn min_max_argument_count() -> Mistake {
    Mistake {
        name: "min_max_argument_count",
        sources: [
            ml("print(\"${min(1, 2, 3)}\")\n"),
            ml("print \"${min 1 2 3}\"\n"),
            py("print(f\"{min(1, 2, 3)}\")\n"),
            ts("print(`${min(1, 2, 3)}`);\n"),
        ],
        positions: ["1:0", "1:0", "2:0", "2:0"],
        message: "`min` compares exactly two values, but this call passes 3. Write `min(a, b)`, and nest calls to compare more: `min(a, min(b, c))`.",
        warning: false,
    }
}

fn mistakes() -> Vec<Mistake> {
    vec![
        type_mismatch(),
        unknown_name(),
        wrong_argument_count(),
        min_max_argument_count(),
        not_a_function(),
        unhandled_arithmetic(),
        unhandled_effect(),
        discarded_value(),
        unused_variable(),
        unused_parameter(),
        unknown_variant_field(),
    ]
}

/// The line the CLI prints for `mistake` in `flavor`.
fn expected_line(mistake: &Mistake, flavor: &str, position: &str) -> String {
    if mistake.warning {
        format!("  {position}  warning: {}", mistake.message)
    } else {
        format!("main.{flavor}:{position}: {}", mistake.message)
    }
}

/// The message format: a capitalised or code-led problem sentence, then at
/// least one more sentence with the fix, all short and full-stopped.
fn assert_well_formed(name: &str, message: &str) {
    let first = message.chars().next().expect("non-empty message");
    assert!(
        first.is_uppercase() || first == '`',
        "{name}: starts oddly: {message}"
    );
    assert!(
        message.ends_with('.'),
        "{name}: no closing full stop: {message}"
    );
    assert!(
        message.matches(". ").count() >= 1,
        "{name}: no fix sentence: {message}"
    );
    assert!(
        message.len() <= MAX_MESSAGE,
        "{name}: too long ({}): {message}",
        message.len()
    );
    for jargon in [
        "(s)",
        "codegen",
        "expected '",
        "unexpected token",
        "Replace it with `_`",
    ] {
        assert!(
            !message.contains(jargon),
            "{name}: `{jargon}` in: {message}"
        );
    }
}

/// Every flavor produces the same words at its own position, and nothing else.
#[test]
fn each_mistake_reads_the_same_in_every_flavor() {
    for mistake in mistakes() {
        assert_well_formed(mistake.name, mistake.message);
        let scratch = Scratch::new(mistake.name);
        for ((flavor, source), position) in
            FLAVORS.iter().zip(&mistake.sources).zip(mistake.positions)
        {
            let (code, output) = check(&scratch, flavor, source);
            let case = format!("{} in {flavor}", mistake.name);
            let want = expected_line(&mistake, flavor, position);
            assert!(
                output.lines().any(|line| line == want),
                "{case}: missing\n{want}\n--- got ---\n{output}"
            );
            assert_eq!(
                output.matches(mistake.message).count(),
                1,
                "{case}: reported once\n{output}"
            );
            let findings = output
                .lines()
                .filter(|line| {
                    line.strip_prefix(&format!("main.{flavor}:"))
                        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
                        || line.contains("  warning: ")
                })
                .count();
            assert_eq!(findings, 1, "{case}: exactly one diagnostic\n{output}");
            assert_eq!(
                code,
                i32::from(!mistake.warning),
                "{case}: exit code\n{output}"
            );
        }
    }
}

/// A Default-flavor `let` in ML is refused by name with the ML spelling,
/// instead of declaring a function called `let`.
#[test]
fn ml_let_is_refused_with_the_ml_binding_form() {
    let scratch = Scratch::new("ml_let");
    for (source, position) in [
        ("let idle = 3\nprint \"done\"\n", "1:0"),
        ("main () =\n    let idle = 3\n    print \"done\"\n", "2:4"),
        ("let label : int = \"seven\"\n", "1:0"),
    ] {
        let (code, output) = check(&scratch, "ospml", source);
        let want = format!(
            "main.ospml:{position}: ML-flavor Osprey has no `let`. Remove it and bind the value as `name = value`."
        );
        assert!(
            output.lines().any(|line| line == want),
            "{source}\nmissing {want}\n{output}"
        );
        assert!(
            !output.contains("parameter `idle`"),
            "{source}: read as a function\n{output}"
        );
        assert_eq!(code, 1, "{source}: exit code\n{output}");
    }
    // ML curries, so one argument too many applies the result: the nuance is
    // the language's, and the words still name the type and the fix.
    let (code, output) = check(
        &scratch,
        "ospml",
        "shout x = \"${x}!\"\nprint (shout 1 2)\n",
    );
    assert!(
        output.lines().any(|line| line
            == "main.ospml:2:0: `string` is not a function, so it cannot be called. Call a function, or drop the call's arguments."),
        "{output}"
    );
    assert_eq!(code, 1, "{output}");
    let (code, output) = check(&scratch, "ospml", "do work ()\n");
    assert!(
        output.contains("`do` is reserved for future ML-flavor syntax. Use another name."),
        "{output}"
    );
    assert_eq!(code, 1, "{output}");
}

/// Plural nouns follow the count, both ways round.
#[test]
fn argument_counts_read_as_plain_english() {
    let scratch = Scratch::new("arity_plural");
    for (call, want) in [
        (
            "pair(1)",
            "This call passes 1 argument, but the function takes 2. Pass exactly 2.",
        ),
        (
            "pair()",
            "This call passes 0 arguments, but the function takes 2. Pass exactly 2.",
        ),
        (
            "pair(1, 2, 3)",
            "This call passes 3 arguments, but the function takes 2. Pass exactly 2.",
        ),
    ] {
        let source =
            format!("fn pair(a: int, b: int) -> string = \"${{a}}${{b}}\"\nprint({call})\n");
        let (code, output) = check(&scratch, "osp", &source);
        assert!(
            output
                .lines()
                .any(|line| line.starts_with("main.osp:2:") && line.ends_with(want)),
            "{call}\n{output}"
        );
        assert_eq!(code, 1, "{call}\n{output}");
    }
}

/// Python spells `min` and `max` with one iterable or with `key=` and
/// `default=`; Osprey's builtins take two values, so each Python-only form
/// names what it passed and the two-argument form ([BUILTIN-MIN-MAX-TYPE]).
/// A program that defines its own `min` keeps its own.
#[test]
fn python_min_and_max_forms_name_the_two_argument_form() {
    let scratch = Scratch::new("python_min_max");
    for (call, message) in [
        ("max([1, 2])", "`max` compares exactly two values, but this call passes 1 value. Write `max(a, b)`, and nest calls to compare more: `max(a, max(b, c))`."),
        ("min(1, 2, key=abs)", "`min` takes no named arguments, but this call passes `key=`. Write `min(a, b)` with two values of one numeric type."),
        ("max(1, 2, default=0)", "`max` takes no named arguments, but this call passes `default=`. Write `max(a, b)` with two values of one numeric type."),
    ] {
        assert_well_formed(call, message);
        let (code, output) = check(&scratch, "py", &py(&format!("print(f\"{{{call}}}\")\n")));
        assert_eq!(code, 1, "{call}: {output}");
        assert!(output.contains(&format!("main.py:2:0: {message}")), "{call}: {output}");
    }
    let own = py("def min(a, b, c):\n    return f\"{a}{b}{c}\"\n\nprint(f\"{min(1, 2, 3)}\")\n");
    let (code, output) = check(&scratch, "py", &own);
    assert_eq!(
        code, 0,
        "a program's own `min` is not the builtin: {output}"
    );
}

/// A wrong indent reports where it is, and never "remove `export`" advice on
/// the correct lines after it: the broken indent ended the module early, so
/// that advice would break working code (#607). A namespace's own redundant
/// `export`, in a file that parses, still gets it.
#[test]
fn a_wrong_indent_never_advises_removing_a_needed_export() {
    let scratch = Scratch::new("ml_indent_export");
    let advice =
        "Namespace declarations are already public, so `export` is not needed here. Remove it.";
    for deep in [
        "        export walk n = match n >= 1\n        true => 0\n        false => 1\n",
        "        export walk n = 1\n",
    ] {
        let source = format!(
            "namespace demo\n\nmodule M\n    a = 1\n{deep}\n    export b = 2\n    export c = 3\n"
        );
        let (code, output) = check(&scratch, "ospml", &source);
        assert_eq!(code, 1, "{output}");
        assert!(
            output.contains("main.ospml:5:"),
            "the error is at the wrong indent: {output}"
        );
        assert!(
            !output.contains(advice),
            "no export advice after a syntax error: {output}"
        );
        assert_eq!(
            output.matches("main.ospml:").count(),
            1,
            "one error for one wrong indent: {output}"
        );
        let deeper = "main.ospml:5:8: This line is indented deeper than the line before it, which does not open a block. Line it up with the line before it (4 spaces).";
        assert!(
            output.contains(deeper),
            "the error names the indent it expected: {output}"
        );
        assert_well_formed("deeper", deeper.trim_start_matches("main.ospml:5:8: "));
    }
    // At the top level the expected indent is none.
    let (_, top) = check(&scratch, "ospml", "a = 1\n    b = 2\n");
    assert!(
        top.contains("main.ospml:2:4: This line is indented deeper than the line before it, which does not open a block. Line it up with the line before it (0 spaces)."),
        "{top}"
    );
    let (code, output) = check(&scratch, "ospml", "namespace demo\n\nexport b = 2\n");
    assert_eq!(code, 1, "{output}");
    assert!(
        output.contains(&format!("main.ospml:3:0: {advice}")),
        "{output}"
    );
}
