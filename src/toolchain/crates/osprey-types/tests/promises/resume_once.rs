//! No flavor accepts an operation that a handler may answer more than once,
//! nor an arm that may answer one twice. [MULTI-HANDLE-ONCE] [MULTI-DEFERRED]
use super::{accepted, refused};
use osprey_syntax::Flavor::{self, Default, Ml, Python, TypeScript};

const TWICE: &str = "may resume more than once";
const NOT_HERE: &str = "`resume` works only directly inside a control operation arm";
const VALUE_ARM: &str = "owns no continuation";

/// Arms of `ask t` in the Default flavor that could answer twice.
const TWICE_ARMS: &[(&str, &str, &str)] = &[
    ("one after the other", "let a = resume(1)\nresume(a)", TWICE),
    ("inside its own argument", "resume(resume(1))", TWICE),
    ("both operands", "wrapAdd(resume(1), resume(2))", TWICE),
    ("both sides of a sum", "resume(1) + resume(2)", TWICE),
    ("text", "let s = \"${resume(1)} ${resume(2)}\"\nlength(s)", TWICE),
    ("a list", "let s = [resume(1), resume(2)]\nlistLength(s)", TWICE),
    ("a list, then the answer", "let s = [resume(1), 5]\nresume(2)", TWICE),
    ("a record", "let a = { x: resume(1), y: resume(2) }\na.x", TWICE),
    ("an index", "let a = [1, 2][resume(0)] ?: resume(1)\na", TWICE),
    ("a pipe", "resume(1) |> wrapAdd(resume(2))", TWICE),
    ("a matched value", "match resume(1) {\n 0 => resume(2)\n _ => 3\n}", TWICE),
    ("one arm, then again", "let a = match t {\n 0 => resume(1)\n _ => 3\n}\nresume(a)", TWICE),
    ("deep in one arm", "match t {\n 0 => 1\n _ => { let q = resume(1)\n match q { 0 => 1\n _ => resume(3) } }\n}", TWICE),
    ("an if, then again", "let a = if t > 0 { resume(1) } else { 3 }\nresume(a)", TWICE),
    ("both sides of and", "let a = resume(1) > 0 && resume(2) > 0\nif a { 1 } else { 2 }", TWICE),
    ("both sides of or", "let a = resume(1) > 0 || resume(2) > 0\nif a { 1 } else { 2 }", TWICE),
    ("under a minus", "let a = -resume(1)\nwrapAdd(a, resume(2))", TWICE),
    ("under a mask", "mask Async { wrapAdd(resume(1), resume(2)) }", TWICE),
    ("around another handler", "let a = {\n handle Say { say n => n }\n resume(perform Say.say(3))\n}\nresume(a)", TWICE),
    ("a lambda", "let f = fn(x) => resume(x)\nwrapAdd(f(1), f(2))", NOT_HERE),
    ("a fold", "range(0, 3) |> fold(0, fn(a, x) => resume(a))", NOT_HERE),
    ("a mapped list", "listLength(mapList([1, 2], fn(x) => resume(x)))", NOT_HERE),
    ("a use callback", "use x <- each(3)\nresume(x)", NOT_HERE),
    ("another fiber", "let a = spawn(deadline: 500) resume(1)\nawait(a) ?: 0", NOT_HERE),
    ("a return clause", "handle Say {\n say n => n\n return v => resume(v)\n}\nperform Say.say(3)", NOT_HERE),
    ("a finally clause", "handle Say {\n say n => n\n finally => { let z = resume(5)\n print(\"${z}\") }\n}\nperform Say.say(3)", NOT_HERE),
    ("a value operation's arm", "handle Say { say n => resume(n) }\nwrapAdd(perform Say.say(3), perform Say.say(4))", VALUE_ARM),
];

const ONCE_ARMS: &[(&str, &str)] = &[
    ("once", "resume(1)"),
    ("never", "7"),
    (
        "one in each arm",
        "match t {\n 0 => resume(1)\n 1 => resume(2)\n _ => 3\n}",
    ),
    (
        "one in each branch",
        "if t > 0 { resume(1) } else { resume(2) }",
    ),
    ("one, and work after it", "let a = resume(t)\nwrapAdd(a, 1)"),
    (
        "one inside another handler",
        "handle Say { say n => n }\nresume(perform Say.say(3))",
    ),
];

fn default_program(arm: &str) -> String {
    format!(
        "effect Async {{\n control once ask: fn(int) -> int\n}}\neffect Say {{\n say: fn(int) -> int\n}}\nfn each(n, f) = wrapAdd(f(n), f(n))\nfn main() = {{\n let total = {{\n handle Async {{\n ask t => {{\n{arm}\n}}\n }}\n wrapAdd(perform Async.ask(1), 1)\n }}\n print(\"${{total}}\")\n}}\n"
    )
}

#[test]
fn an_arm_answers_at_most_once_on_every_path() {
    for (name, arm, reason) in TWICE_ARMS {
        refused(name, Default, &default_program(arm), &[reason]);
    }
    for (name, arm) in ONCE_ARMS {
        accepted(name, Default, &default_program(arm));
    }
}

/// The same programs without the word `once`: a plain `control` means it.
#[test]
fn an_operation_answers_once_when_its_declaration_says_nothing() {
    for (name, arm, reason) in TWICE_ARMS {
        let plain = default_program(arm).replace("control once", "control");
        refused(name, Default, &plain, &[reason]);
    }
}

#[test]
fn an_abort_arm_never_answers() {
    for (name, arm) in ONCE_ARMS.iter().filter(|(_, arm)| arm.contains("resume")) {
        let source = default_program(arm)
            .replace(
                "control once ask: fn(int) -> int",
                "control abort ask: fn(int) -> never",
            )
            .replace("wrapAdd(perform Async.ask(1), 1)", "perform Async.ask(1)");
        refused(name, Default, &source, &["there is nothing to resume"]);
    }
}

fn typescript(arm: &str) -> String {
    format!(
        "// osprey: flavor=typescript\ninterface Ask extends Effect {{\n  ask(n: int): Control<int>;\n}}\nfunction go(): int {{ return perform<Ask>().ask(1); }}\nconst r = handle<Ask>({{ ask: (n) => {arm} }}, () => go());\nconsole.log(`${{r}}`);\n"
    )
}

fn python(arm: &str) -> String {
    format!(
        "# osprey: flavor=python\n@effect\nclass Ask:\n    @control\n    def ask(n: int) -> int: ...\n\n\n@handler(Ask)\nclass answer:\n    def ask(n):\n{arm}\n\n\nwith answer:\n    print(f\"{{perform(Ask.ask(1))}}\")\n"
    )
}

fn ml(arm: &str) -> String {
    format!(
        "// osprey: flavor=ml\neffect Ask\n    control ask : int => int\n\ngo () = perform Ask.ask 1\n\nr =\n    handle Ask\n        ask n => {arm}\n    go ()\nprint \"${{r}}\"\n"
    )
}

type Program = fn(&str) -> String;

#[test]
fn the_other_flavors_answer_once_too() {
    let twice: &[(Flavor, Program, &str)] = &[
        (TypeScript, typescript, "{ const a = resume(1); return resume(a); }"),
        (TypeScript, typescript, "{ const a = [resume(1), resume(2)]; return 1; }"),
        (TypeScript, typescript, "(n > 0 ? resume(1) : 3) + resume(2)"),
        (TypeScript, typescript, "{ const b = resume(1) > 0 && resume(2) > 0; return 1; }"),
        (TypeScript, typescript, "{ let a = 0; a = resume(1); a = resume(2); return a; }"),
        (TypeScript, typescript, "{ if (n > 0) { resume(1); } return resume(2); }"),
        (Python, python, "        a = resume(1)\n        return resume(a)"),
        (Python, python, "        if n > 0:\n            resume(1)\n        return resume(2)"),
        (Python, python, "        return resume(resume(n))"),
        (Ml, ml, "resume (resume 1)"),
        (Ml, ml, "\n            a = resume 1\n            resume a"),
        (Ml, ml, "\n            a = [resume 1, resume 2]\n            1"),
        (Ml, ml, "\n            a = match n\n                0 => 1\n                _ => resume 2\n            resume a"),
    ];
    for (flavor, program, arm) in twice {
        refused(arm, *flavor, &program(arm), &[TWICE]);
    }
    let elsewhere: &[(Flavor, Program, &str)] = &[
        (TypeScript, typescript, "{ const b = [1, 2].map((x) => resume(x)); return 1; }"),
        (Python, python, "        t = [resume(i) for i in range(3)]\n        return 1"),
        (Python, python, "        t = 0\n        for i in range(3):\n            t = resume(i)\n        return t"),
        (Ml, ml, "\n            f = \\x => resume x\n            f (f 1)"),
    ];
    for (flavor, program, arm) in elsewhere {
        refused(arm, *flavor, &program(arm), &[NOT_HERE]);
    }
    let once: &[(Flavor, Program, &str)] = &[
        (TypeScript, typescript, "resume(1)"),
        (TypeScript, typescript, "n > 0 ? resume(1) : resume(2)"),
        (
            TypeScript,
            typescript,
            "{ if (n > 0) { return resume(1); } return resume(2); }",
        ),
        (Python, python, "        return resume(n)"),
        (Ml, ml, "resume 1"),
        (
            Ml,
            ml,
            "match n\n            0 => resume 1\n            _ => resume 2",
        ),
    ];
    for (flavor, program, arm) in once {
        accepted(arm, *flavor, &program(arm));
    }
}

/// An operation cannot ask for more answers, in any flavor that has the words.
#[test]
fn no_flavor_declares_a_multishot_operation() {
    let words = "not supported";
    for (flavor, source) in [
        (Default, "effect Choice {\n control many pick: fn(int) -> int\n}\n"),
        (Default, "effect Choice {\n replayable count: fn() -> int\n}\n"),
        (Ml, "// osprey: flavor=ml\neffect Choice\n    control many pick : int => int\n"),
        (Ml, "// osprey: flavor=ml\neffect Choice\n    replayable count : Unit => int\n"),
        (TypeScript, "// osprey: flavor=typescript\ninterface Choice extends Effect {\n  pick(option: int): Many<int>;\n}\n"),
        (TypeScript, "// osprey: flavor=typescript\ninterface Choice extends Effect {\n  count(): Replayable<int>;\n}\n"),
        (Python, "# osprey: flavor=python\n@effect\nclass Choice:\n    @control\n    @many\n    def pick(option: int) -> int: ...\n"),
        (Python, "# osprey: flavor=python\n@effect\nclass Choice:\n    @replayable\n    def count() -> int: ...\n"),
    ] {
        refused(source, flavor, source, &[words]);
    }
}
