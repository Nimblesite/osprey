//! What the compiler says about a wrong call: every kind, in every flavor, to
//! the builtin itself and to a second name of it [BUILTIN-VALUES], and which
//! arguments a call may name [CALL-ARGUMENTS]. Each expected line, column and
//! text is written by hand.

use super::builtin_names::command;
use super::{finished, Scratch};

const TEXT_INT: &str =
    "The types `string` and `int` do not match. Change one side so both have the same type.";
const INT_TEXT: &str =
    "The types `int` and `string` do not match. Change one side so both have the same type.";
const NONE_OF_ONE: &str = "This call passes 0 arguments, but the function takes 1. Pass exactly 1.";
const TWO_OF_ONE: &str = "This call passes 2 arguments, but the function takes 1. Pass exactly 1.";
const ONE_OF_TWO: &str = "This call passes 1 argument, but the function takes 2. Pass exactly 2.";
const TWO_OF_THREE: &str =
    "This call passes 2 arguments, but the function takes 3. Pass exactly 3.";
const THREE_OF_TWO: &str =
    "This call passes 3 arguments, but the function takes 2. Pass exactly 2.";
const NO_TEXT: &str = "`trim` has no parameter `text`. Its parameter is `s`.";
const NO_COUNT: &str = "`take` has no parameter `count`. Its parameters are `s`, `n`.";
const TWICE: &str = "This call passes `s` to `take` twice. Pass it once.";
const N_TWICE: &str = "This call passes `n` to `take` twice. Pass it once.";
const SOME: &str = "This call names only some of its arguments. Name all of them, or none.";

/// `osprey` on `source`, held to `errors` (`line:column: text`) under each way
/// to compile it, and to have run nothing.
fn assert_refuses(scratch: &Scratch, file: &str, source: &str, errors: &[String]) {
    let expected: Vec<_> = errors.iter().map(|at| format!("{file}:{at}\n")).collect();
    for flag in ["--check", "--llvm", "--run"] {
        let mut ran = command(scratch, file, source, &[flag]);
        let (code, stdout, stderr) = finished(&mut ran);
        let said = stderr.replace(&format!("{}/", scratch.0.display()), "");
        assert_eq!(said, expected.concat(), "{flag} {source}");
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{flag} {source}");
    }
}

/// One flavor's program: what stands before the calls and after them, how a
/// call is printed, the column its error names, and each wrong call.
struct Flavor {
    file: &'static str,
    before: &'static str,
    print: (&'static str, &'static str),
    after: &'static str,
    column: usize,
    calls: &'static [(&'static str, &'static str)],
}

/// `TRIM` and `TAKE` stand for the builtin and for its second name.
const FLAVORS: [Flavor; 5] = [
    Flavor {
        file: "wrong.osp",
        before: "let snip = trim\nlet grab = take\n",
        print: ("print(", ")\n"),
        after: "",
        column: 0,
        calls: &[
            ("TRIM(3)", TEXT_INT),
            ("TAKE(3, 1)", TEXT_INT),
            ("TAKE(\"é\", \"b\")", INT_TEXT),
            ("TRIM()", NONE_OF_ONE),
            ("TRIM(\"a\", \"b\")", TWO_OF_ONE),
            ("TAKE(\"a\")", ONE_OF_TWO),
            ("TAKE(\"a\", 1, 2)", THREE_OF_TWO),
            ("TRIM(text: \"a\")", NO_TEXT),
            ("TAKE(s: \"a\", count: 1)", NO_COUNT),
            ("TAKE(count: 1, s: \"a\")", NO_COUNT),
            ("TAKE(s: \"a\", n: 1, count: 1)", NO_COUNT),
            ("TAKE(s: \"a\", s: \"b\")", TWICE),
            ("TAKE(s: \"a\", n: 1, s: \"b\")", TWICE),
            ("TAKE(s: \"a\")", ONE_OF_TWO),
            ("TAKE(n: 1)", ONE_OF_TWO),
            ("TAKE(n: \"b\", s: \"a\")", INT_TEXT),
        ],
    },
    Flavor {
        file: "wrong.ospml",
        before: "snip = trim\ngrab = take\n",
        print: ("print (", ")\n"),
        after: "",
        column: 0,
        calls: &[
            ("TRIM 3", TEXT_INT),
            ("TAKE (3, 1)", TEXT_INT),
            ("TAKE (\"é\", \"b\")", INT_TEXT),
            ("TRIM ()", NONE_OF_ONE),
            ("TRIM (\"a\", \"b\")", TWO_OF_ONE),
            ("TAKE \"a\"", ONE_OF_TWO),
            ("TAKE (\"a\", 1, 2)", THREE_OF_TWO),
        ],
    },
    Flavor {
        file: "wrong.py",
        before: "# osprey: flavor=python\nsnip = trim\ngrab = take\n",
        print: ("print(", ")\n"),
        after: "",
        column: 0,
        calls: &[
            ("TRIM(3)", TEXT_INT),
            ("TAKE(3, 1)", TEXT_INT),
            ("TAKE(\"é\", \"b\")", INT_TEXT),
            ("TRIM()", NONE_OF_ONE),
            ("TRIM(\"a\", \"b\")", TWO_OF_ONE),
            ("TAKE(\"a\")", ONE_OF_TWO),
            ("TAKE(\"a\", 1, 2)", THREE_OF_TWO),
            ("TRIM(text=\"a\")", NO_TEXT),
            ("TAKE(s=\"a\", count=1)", NO_COUNT),
            ("TAKE(\"a\", count=1)", NO_COUNT),
            ("TAKE(s=\"a\", s=\"b\")", TWICE),
            ("TAKE(\"a\", s=\"b\")", TWICE),
            ("TAKE(\"a\", 1, n=2)", N_TWICE),
            ("TAKE(\"a\", n=\"b\")", INT_TEXT),
            ("TAKE(n=1)", ONE_OF_TWO),
            ("TAKE(n=\"b\", s=\"a\")", INT_TEXT),
        ],
    },
    Flavor {
        file: "wrong.ts",
        before: "const snip = trim;\nconst grab = take;\n",
        print: ("print(", ");\n"),
        after: "",
        column: 0,
        calls: &[
            ("TRIM(3)", TEXT_INT),
            ("TAKE(3, 1)", TEXT_INT),
            ("TAKE(\"é\", \"b\")", INT_TEXT),
            ("TRIM()", NONE_OF_ONE),
            ("TRIM(\"a\", \"b\")", TWO_OF_ONE),
            ("TAKE(\"a\")", ONE_OF_TWO),
            ("TAKE(\"a\", 1, 2)", THREE_OF_TWO),
        ],
    },
    Flavor {
        file: "wrong.dart",
        before: "void main() {\n  final snip = trim;\n  final grab = take;\n",
        print: ("  print(", ");\n"),
        after: "}\n",
        column: 2,
        calls: &[
            ("TRIM(3)", TEXT_INT),
            ("TAKE(3, 1)", TEXT_INT),
            ("TAKE('é', 'b')", INT_TEXT),
            ("TRIM()", NONE_OF_ONE),
            ("TRIM('a', 'b')", TWO_OF_ONE),
            ("TAKE('a')", ONE_OF_TWO),
            ("TAKE('a', 1, 2)", THREE_OF_TWO),
            ("TRIM(text: 'a')", NO_TEXT),
            ("TAKE(s: 'a', count: 1)", NO_COUNT),
            ("TAKE('a', count: 1)", NO_COUNT),
            ("TAKE('a', 1, n: 2)", N_TWICE),
            ("TAKE('a', n: 'b')", INT_TEXT),
        ],
    },
];

#[test]
fn a_wrong_call_reads_the_same_through_a_second_name_in_every_flavor() {
    let scratch = Scratch::new("wrong_calls");
    for flavor in FLAVORS {
        let (open, close) = flavor.print;
        let mut source = flavor.before.to_owned();
        let mut errors = Vec::new();
        for (call, text) in flavor.calls {
            for (trim, take) in [("snip", "grab"), ("trim", "take")] {
                let call = call.replace("TRIM", trim).replace("TAKE", take);
                errors.push(format!(
                    "{}:{}: {text}",
                    source.lines().count() + 1,
                    flavor.column
                ));
                source = [&source, open, &call, close].concat();
            }
        }
        source.push_str(flavor.after);
        assert_refuses(&scratch, flavor.file, &source, &errors);
    }
}

/// [CALL-ARGUMENTS]: a call of a function, a method call, an extern and a
/// module's function, each with one thing wrong at the line shown.
const DECLARED: [(&str, &str, &str); 18] = [
    (
        "osp",
        "pick(z: 1, b: 2)",
        "`pick` has no parameter `z`. Its parameters are `a`, `b`.",
    ),
    (
        "osp",
        "pick(a: 1, B: 2)",
        "`pick` has no parameter `B`. Its parameters are `a`, `b`.",
    ),
    (
        "osp",
        "pick(a: 1, a: 2)",
        "This call passes `a` to `pick` twice. Pass it once.",
    ),
    ("osp", "pick(b: 1)", ONE_OF_TWO),
    (
        "osp",
        "pick(a: 1, b: 2, c: 3)",
        "`pick` has no parameter `c`. Its parameters are `a`, `b`.",
    ),
    (
        "osp",
        "none(a: 1)",
        "`none` takes no arguments, but this call passes `a`. Remove it.",
    ),
    (
        "osp",
        "one(x: 1)",
        "`one` has no parameter `x`. Its parameter is `a`.",
    ),
    (
        "osp",
        "1.pick(z: 2)",
        "`pick` has no parameter `z`. Its parameters are `a`, `b`.",
    ),
    (
        "osp",
        "1.pick(a: 2)",
        "This call passes `a` to `pick` twice. Pass it once.",
    ),
    (
        "osp",
        "labs(m: 2)",
        "`labs` has no parameter `m`. Its parameter is `n`.",
    ),
    (
        "py",
        "pick(z=1, b=2)",
        "`pick` has no parameter `z`. Its parameters are `a`, `b`.",
    ),
    (
        "py",
        "pick(1, z=2)",
        "`pick` has no parameter `z`. Its parameters are `a`, `b`.",
    ),
    (
        "py",
        "pick(b=1, b=2)",
        "This call passes `b` to `pick` twice. Pass it once.",
    ),
    (
        "py",
        "pick(1, a=2)",
        "This call passes `a` to `pick` twice. Pass it once.",
    ),
    (
        "py",
        "pick(1, 2, b=3)",
        "This call passes `b` to `pick` twice. Pass it once.",
    ),
    ("py", "pick(1, b=\"x\")", INT_TEXT),
    ("py", "most(1, c=2)", TWO_OF_THREE),
    ("py", "pick(a=1)", ONE_OF_TWO),
];

#[test]
fn a_call_names_each_parameter_of_a_declaration_once() {
    let scratch = Scratch::new("wrong_names");
    let osp = "extern fn labs(n: int) -> int\nfn pick(a: int, b: int) -> int = b\nfn one(a: int) -> int = a\nfn none() -> int = 0\n";
    let py = "# osprey: flavor=python\ndef pick(a: int, b: int) -> int:\n    return b\n\ndef most(a: int, b: int, c: int) -> int:\n    return c\n\n";
    for (extension, declared) in [("osp", osp), ("py", py)] {
        let calls = DECLARED.iter().filter(|(own, ..)| *own == extension);
        let (mut source, mut errors) = (declared.to_owned(), Vec::new());
        for (_, call, text) in calls {
            errors.push(format!("{}:0: {text}", source.lines().count() + 1));
            source.extend(["print(", call, ")\n"]);
        }
        assert_refuses(&scratch, &format!("names.{extension}"), &source, &errors);
    }
    // A parameter that has the function's name is a value, which has no names.
    let hidden = "# osprey: flavor=python\ndef pick(a: int, b: int) -> int:\n    return b\n\nprint((lambda pick: pick(1, b=2))(pick))\n";
    let unnamed = format!("5:7: {SOME}");
    assert_refuses(&scratch, "hidden.py", hidden, &[unnamed]);
    // Dart says it where the name is written the second time.
    let dart = "int pick(int a, {required int b}) => b;\nvoid main() {\n  print(pick(1, b: 1, b: 2));\n}\n";
    let twice = "3:22: This call passes `b` twice. Pass it once.".to_owned();
    assert_refuses(&scratch, "names.dart", dart, &[twice]);
}

/// A Dart call of a declared function, a method and a named constructor, each
/// with one argument that nothing takes (#961).
#[test]
fn dart_names_the_argument_that_no_parameter_takes() {
    let scratch = Scratch::new("dart_unknown_names");
    let calls = [
        (
            "pick(1, q: 2)",
            "`pick` has no parameter `q`. Its parameters are `a`, `b`.",
        ),
        (
            "tail(1, q: 2)",
            "`tail` has no parameter `q`. Its parameters are `a`, `z`.",
        ),
        (
            "P.still(1, q: 2)",
            "`P_still` has no parameter `q`. Its parameters are `a`, `w`.",
        ),
        (
            "P.named(q: 2).x",
            "`P_named` has no parameter `q`. Its parameter is `k`.",
        ),
        (
            "pick(1, 2, b: 2)",
            "This call passes 3 arguments, but the function takes 2. Pass exactly 2.",
        ),
        (
            "pick(1, 2, 3, b: 2)",
            "This call passes 4 arguments, but the function takes 2. Pass exactly 2.",
        ),
    ];
    let mut source = "class P {
  final int x;
  P.named({int k = 1}) : x = k;
  static int still(int a, {int w = 0}) => a + w;
}
int pick(int a, {required int b}) => a + b;
int tail(int a, {int z = 1}) => a + z;
void main() {
"
    .to_owned();
    let library = scratch.0.file_name().map(|name| name.to_string_lossy());
    let library = library.unwrap_or_default().replace('-', "_");
    let mut errors = Vec::new();
    for (call, text) in calls {
        // The first name in the text is the function's, in its library.
        let text = match text.strip_prefix('`') {
            Some(text) => format!("`{library}::{text}"),
            None => text.to_owned(),
        };
        errors.push(format!("{}:2: {text}", source.lines().count() + 1));
        source = [&source, "  print(", call, ");\n"].concat();
    }
    source.push_str("}\n");
    assert_refuses(&scratch, "unknown.dart", &source, &errors);
}

#[test]
fn a_wrong_name_hides_no_other_error_in_the_call() {
    let scratch = Scratch::new("wrong_inside");
    let source = "# osprey: flavor=python\nprint(trim(text=missing))\nprint(take(missing, s=1))\n";
    let mut ran = command(&scratch, "inside.py", source, &["--check"]);
    let (code, stdout, stderr) = finished(&mut ran);
    assert_eq!((code, stdout.as_str()), (Some(1), ""), "{stderr}");
    let said = stderr.replace(&format!("{}/", scratch.0.display()), "");
    let line = |at: usize, text: &str| format!("inside.py:{at}:0: {text}\n");
    let unknown = "`missing` is not defined here. Check its spelling, or define or import it before this line.";
    let expected = [
        line(2, NO_TEXT),
        line(2, unknown),
        line(3, TWICE),
        line(3, unknown),
    ];
    assert_eq!(said, expected.concat());
}

/// Every order of the names gives each value to the parameter it names; a
/// function value takes its arguments by place, whatever they are called.
#[test]
fn a_named_argument_reaches_its_parameter_in_every_order() {
    let scratch = Scratch::new("right_names");
    let osp = "let grab = take\n\
        fn last(a: int, b: int) -> int = b\n\
        fn held(last: (int, int) -> int) -> int = last(b: 1, a: 10)\n\
        fn first(a: int, b: int) -> int = a\n\
        print(take(s: \"héllo\", n: 1))\nprint(take(n: 1, s: \"héllo\"))\n\
        print(grab(n: 0, s: \"abc\"))\nprint(grab(s: \"\", n: 9))\n\
        print(replace(replacement: \"+\", s: \"a-b\", needle: \"-\"))\nprint(replace(needle: \"-\", replacement: \"+\", s: \"a-b\"))\n\
        print(\"a-b\".replace(replacement: \"+\", needle: \"-\"))\n\
        print(take(n: length(s: \"ab\"), s: toUpperCase(s: \"xyz\")))\n\
        print(last(a: 1, b: 10))\nprint(last(b: 10, a: 1))\nprint(1.last(b: 10))\n\
        print(held(first))\nprint(held(last: last))\n\
        fn other(last: (int, int) -> int) -> int = last(x: 3, y: 4)\nprint(other(first))\n\
        fn local() -> int = {\n    let last = first\n    last(y: 5, x: 6)\n}\nprint(local())\n";
    let py = "# osprey: flavor=python\ngrab = take\ndef last(a: int, b: int) -> int:\n    return b\n\
        print(take(s=\"abc\", n=2))\nprint(grab(n=2, s=\"abc\"))\nprint(last(b=-1, a=5))\nprint(last(a=5, b=-1))\n";
    let answers =
        "h\nh\n\n\nSuccess(a+b)\nSuccess(a+b)\nSuccess(a+b)\nXY\n10\n10\n10\n1\n10\n3\n5\n";
    for (file, source, answers) in [
        ("right.osp", osp, answers),
        ("right.py", py, "ab\nab\n-1\n-1\n"),
    ] {
        for memory in ["--memory=gc", "--memory=arc"] {
            let mut run = command(&scratch, file, source, &["--run", memory]);
            let (code, stdout, stderr) = finished(&mut run);
            assert_eq!((code, stderr.as_str()), (Some(0), ""), "{file} {memory}");
            assert_eq!(stdout, answers, "{file} {memory}");
        }
    }
}

/// Python's usual call: the first arguments by place, the rest by name. Every
/// number given by place, every order of the names and every kind of function
/// [CALL-ARGUMENTS].
#[test]
fn arguments_by_place_then_by_name_fill_the_parameters_that_are_left() {
    let scratch = Scratch::new("mixed_names");
    let before = "# osprey: flavor=python\ngrab = replace\n\n\
        def say(a: str, b: str, c: str) -> str:\n    return f\"{a}{b}{c}\"\n\n\
        def show(a: str, b: str):\n    print(f\"{a}-{b}\")\n\n\
        def count(a: str, b: str) -> str:\n    return \"!\" if a == b else count(a, b=a)\n\n\
        def same[T](a: T, b: T) -> T:\n    return b\n\n\
        held = lambda a, b: a + b\nagain = say\n";
    let calls = [
        ("print(say(\"x\", \"y\", c=\"z\"))", "xyz"),
        ("print(say(\"x\", b=\"y\", c=\"z\"))", "xyz"),
        ("print(say(\"x\", c=\"z\", b=\"y\"))", "xyz"),
        ("print(say(c=\"z\", a=\"x\", b=\"y\"))", "xyz"),
        (
            "print(say(\"x\", c=say(\"1\", c=\"3\", b=\"2\"), b=\"y\"))",
            "xy123",
        ),
        ("print(held(b=\"2\", a=\"1\"))", "12"),
        ("print(held(\"1\", b=\"2\"))", "12"),
        ("print(again(c=\"z\", b=\"y\", a=\"x\"))", "xyz"),
        ("show(\"l\", b=\"r\")", "l-r"),
        ("print(count(\"p\", b=\"q\"))", "!"),
        ("print(same(1, b=2))", "2"),
        ("print(same(\"s\", b=\"t\"))", "t"),
        ("print(take(\"abc\", n=2))", "ab"),
        (
            "print(replace(\"a-b\", replacement=\"+\", needle=\"-\"))",
            "Success(a+b)",
        ),
        (
            "print(grab(\"a-b\", \"-\", replacement=\"+\"))",
            "Success(a+b)",
        ),
        (
            "print([say(\"n\", c=f\"{each}\", b=\"-\") for each in range(2)])",
            "[\"n-0\", \"n-1\"]",
        ),
    ];
    let mut source = before.to_owned();
    source.extend(calls.iter().flat_map(|(call, _)| [call, "\n"]));
    let answers: String = calls
        .iter()
        .flat_map(|(_, answer)| [answer, "\n"])
        .collect();
    for memory in ["--memory=gc", "--memory=arc", "--memory=ownership"] {
        let mut run = command(
            &scratch,
            "mixed.py",
            &source,
            &["--run", "--no-warnings", memory],
        );
        let (code, stdout, stderr) = finished(&mut run);
        assert_eq!((code, stderr.as_str()), (Some(0), ""), "{memory}");
        assert_eq!(stdout, answers, "{memory}");
    }
}
