//! A part of a type that nothing has decided reads `_` in a message, never the
//! checker's own number for it. [TYPE-UNDECIDED-SHOWN]
use super::{errors, some};
use osprey_syntax::Flavor::{self, Dart, Default, Ml, Python, TypeScript};

const DECLARED: &str = "type Opt<T> = None | Some { value: T }\n\
     type Box<T> = { held: T }\n\
     fn needs(f: fn(int) -> int) -> int = f(1)\n\
     fn text(s: string) -> string = s\n";

/// Values that leave a part of their type open, and the type a message names.
const VALUES: &[(&str, &str)] = &[
    ("[]", "List<_>"),
    ("[[]]", "List<List<_>>"),
    ("None", "Opt<_>"),
    ("Some { value: [] }", "Opt<List<_>>"),
    ("Map()", "Map<string, _>"),
    ("(fn(x) => x)", "(_) -> _"),
    ("[fn(x) => x]", "List<(_) -> _>"),
    ("Box { held: [] }", "Box<List<_>>"),
    ("Box { held: None }", "Box<Opt<_>>"),
    ("{ a: [], b: 1 }", "{ a: List<_>, b: int }"),
    ("Error { message: \"e\" }", "Result<_, string>"),
    ("Success { value: [] }", "Result<List<_>, _>"),
];

/// Every place a message names the type of a value `V`.
const PLACES: &[&str] = &[
    "let r = V + 1",
    "let r = V + \"a\"",
    "let r = V % 2",
    "let r = -(V)",
    "let r = !(V)",
    "let r = V && true",
    "let r = V == V",
    "let r = V == 1",
    "let r = V < V",
    "let r = (V)(1)",
    "let r = (V).nope",
    "let r = (V)[true]",
    "print(V)",
    "print(toString(V))",
    "print(\"${V}\")",
    "let r = text(V)",
    "let r = needs(V)",
    "let r = length(V)",
    "let r = listSort(V)",
    "let r = listAppend([1], V)",
    "let r = mapSet(V, \"a\", 1)",
    "let r = fold(V, 0, fn(a, b) => a)",
    "let r = min(V, 1)",
    "let r = min(V, V)",
    "let r = wrapAdd(V, V)",
    "let r = toGpu(V)",
    "let r = gpuSum(V)",
    "let r = structuralEquals(V, V)",
    "let r = await(V)",
    "let r = send(V, 1)",
    "V",
    "let r: int = V",
    "let r: List<int> = V",
    "let r: Map<string, int> = V",
    "let r = if V { 1 } else { 2 }",
    "let r = match true {\n  true => V\n  false => 1\n}",
    "let r = match V {\n  true => 1\n  false => 2\n}",
    "let r = match V {\n  { nope } => 1\n  _ => 2\n}",
    "let r = match V {\n  Success { value } => 1\n}",
    "let r = [V, 1]",
    "let r = {V: 1}",
    "let r = {\"a\": V, \"b\": 1}",
    "let r = V ?: 1",
];

fn program(place: &str, value: &str, bound: bool) -> String {
    let (before, used) = if bound {
        (format!("let v = {value}\n"), "v")
    } else {
        (String::new(), value)
    };
    let body = place.replace('V', used);
    format!("{DECLARED}fn main() = {{\n{before}{body}\n0\n}}\n")
}

fn numbered(message: &str) -> bool {
    message
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter_map(|word| word.strip_prefix('t'))
        .any(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Each value, written in place and through a name, in each place: no message
/// holds a number, and enough of them hold a `_` for that to say something.
#[test]
fn no_message_shows_the_checkers_number() {
    let mut leaks = Vec::new();
    let mut open = 0_usize;
    for place in PLACES {
        for (value, _) in VALUES {
            for bound in [false, true] {
                let source = program(place, value, bound);
                let found = errors(place, Default, &source);
                open += found.iter().filter(|message| message.contains('_')).count();
                leaks.extend(found.into_iter().filter(|message| numbered(message)));
            }
        }
    }
    assert!(leaks.is_empty(), "{} leaks:\n{}", leaks.len(), some(&leaks));
    assert!(open > 500, "only {open} messages name an open type");
}

/// The whole type is right, not only free of numbers: what is decided keeps its
/// name, in the message of a plain mismatch and in one of an operator.
#[test]
fn the_decided_parts_keep_their_names() {
    for (value, shown) in VALUES {
        // A `Result` meets `int` and `<` through rules of its own, which do not
        // name its type, so the message of a call is read for it.
        let wanted: &[(&str, String)] = if shown.starts_with("Result") {
            &[(
                "let r = (V)(1)",
                format!("`{shown}` is not a function, so it cannot be called. Call a function, or drop the call's arguments."),
            )]
        } else {
            &[
                (
                    "let r: int = V",
                    format!("In the binding `r`, {}", clash("int", shown)),
                ),
                ("let r = V < V", ordered(shown)),
            ]
        };
        for (place, message) in wanted {
            for bound in [false, true] {
                let source = program(place, value, bound);
                assert_eq!(
                    errors(value, Default, &source),
                    [message.as_str()],
                    "{source}"
                );
            }
        }
    }
}

fn ordered(shown: &str) -> String {
    format!("`{shown}` values cannot be ordered with `<`, because ordering works only on `int`, `float`, `string` and `bool`. Order them by a field of one of those types.")
}

fn clash(wanted: &str, held: &str) -> String {
    format!("the types `{wanted}` and `{held}` do not match. Change one side so both have the same type.")
}

/// Every flavor names an open type the same way.
#[test]
fn every_flavor_writes_an_underscore() {
    let bound = |name: &str, wanted: &str, held: &str| {
        format!("In the binding `{name}`, {}", clash(wanted, held))
    };
    let cases: Vec<(Flavor, &str, Vec<String>)> = vec![
        (Default, "let a = [] < []\n", vec![ordered("List<_>")]),
        (
            Default,
            "let b: int = []\n",
            vec![bound("b", "int", "List<_>")],
        ),
        (Ml, "a = [] < []\n", vec![ordered("List<_>")]),
        (
            Ml,
            "b : int\nb = \\x => x\n",
            vec![bound("b", "int", "(_) -> _")],
        ),
        (Python, "a = [] < []\n", vec![ordered("List<_>")]),
        (
            Python,
            "b: int = [[]]\n",
            vec![bound("b", "int", "List<List<_>>")],
        ),
        (TypeScript, "const a = [] < [];\n", vec![ordered("List<_>")]),
        (
            TypeScript,
            "const b: string = new Map();\n",
            vec![bound("b", "string", "Map<string, _>")],
        ),
        (
            Dart,
            "void main() {\n  print([] < []);\n}\n",
            vec![ordered("List<_>")],
        ),
        (
            Dart,
            "void main() {\n  final f = (x) => x;\n  int b = f;\n  print('$b');\n}\n",
            vec![bound("b", "int", "(_) -> _")],
        ),
    ];
    for (flavor, source, wanted) in cases {
        assert_eq!(
            errors("a flavor", flavor, source),
            wanted,
            "{flavor}: {source}"
        );
    }
}
