//! A capability never leaves the `handle` that binds it. [EFFECTS-INSTANCE]
use super::{accepted, refused};
use osprey_syntax::Flavor::Default;

const FAIL: &str = "effect Fail { die: fn(string) -> int }\n";
const ESCAPES: &[&str] = &["The capability `h` escapes the `handle` that binds it"];

/// Ways out of `handle Fail as h`, each with a call after the handle has ended.
const WAYS_OUT: &[(&str, &str)] = &[
    ("a closure over a closure", "fn add(f, n: int) = fn() => wrapAdd(f(), n)\nfn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nadd(boom, 2)\n}\nfn main() = print(\"${go()()}\")"),
    ("in a map", "fn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nmapSet(Map(), \"k\", boom)\n}\nfn main() = match mapGet(go(), \"k\") { Success { value } => print(\"${value()}\")  Error { message } => print(\"no\") }"),
    ("through a function that returns it", "fn id(x) = x\nfn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nid(boom)\n}\nfn main() = print(\"${go()()}\")"),
    ("from one arm", "fn go(b: bool) = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nmatch b { true => boom  false => fn() => 0 }\n}\nfn main() = print(\"${go(true)()}\")"),
    ("in a Result", "fn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nSuccess { value: boom }\n}\nfn main() = match go() { Success { value } => print(\"${value()}\")  Error { message } => print(\"no\") }"),
    ("a function written last", "fn go() = {\nhandle Fail as h { die _m => 1 }\nfn(n: int) => perform h.die(\"x\")\n}\nfn main() = print(\"${go()(1)}\")"),
    ("in a list of functions made with a callback", "fn run(f) = f\nfn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nlet g = fn() => boom()\nlet k = mapList([1, 2], fn(i) => fn() => g())\nk\n}\nfn main() = forEachList(go(), fn(f) => print(\"${f()}\"))"),
    ("handed to a named function", "fn go(c: instance Fail) -> int = perform c.die(\"x\")\nfn mk() = {\nhandle Fail as h { die _m => 1 }\nfn() => go(h)\n}\nfn main() = print(\"${mk()()}\")"),
    ("kept by another function", "fn keep(f) = fn() => f()\nfn go() = {\nhandle Fail as h { die _m => 1 }\nkeep(fn() => perform h.die(\"x\"))\n}\nfn main() = print(\"${go()()}\")"),
    ("the capability in a list", "fn mk() = {\nhandle Fail as h { die _m => 1 }\nlet xs = listAppend([], h)\nxs\n}\nfn main() = print(\"${listLength(mk())}\")"),
    ("in a union with a declared row", "type Later = L { f: fn() -> int !Fail } | N\nfn mk() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nL { f: boom }\n}\nfn out(x) = match x { L { f } => { handle Fail { die _m => 2 }\n f() }  N => 0 }\nfn main() = print(\"${out(mk())}\")"),
    ("in a list", "fn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\n[boom]\n}\nfn main() = forEachList(go(), fn(f) => print(\"${f()}\"))"),
    ("in a record", "fn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\n{ f: boom }\n}\nfn main() = {\nlet r = go()\nlet f = r.f\nprint(\"${f()}\")\n}"),
    ("out of a record again", "fn go() = {\nhandle Fail as h { die _m => 1 }\nlet boom = fn() => perform h.die(\"x\")\nlet r = { f: boom }\nr.f\n}\nfn main() = print(\"${go()()}\")"),
    ("folded over a list", "fn go() = {\nhandle Fail as h { die _m => 1 }\nfoldList([1], fn() => 0, fn(acc, x) => fn() => perform h.die(\"x\"))\n}\nfn main() = print(\"${go()()}\")"),
];

#[test]
fn nothing_carries_a_capability_out_of_its_handle() {
    for (name, body) in WAYS_OUT {
        refused(name, Default, &format!("{FAIL}{body}"), ESCAPES);
    }
}

/// Places a capability could wait in until its handle has ended.
const HIDING_PLACES: &[(&str, &str, &str)] = &[
    ("a pipeline that runs later", "fn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n range(0, 3) |> map(fn(i) => boom())\n}\nfn main() = print(\"${listLength(toList(mk()))}\")", "Nothing handles `Fail@"),
    ("a channel", "fn mk(c: Channel<List<fn() -> int>>) = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n let s = send(c, [boom])\n 1\n}", "The channel `send` passes `h`"),
    ("an operation's argument", "effect Keep { keep: fn(fn() -> int) -> int }\nfn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n perform Keep.keep(boom)\n}\n", "The `perform` passes `h`"),
    ("a cell", "effect Set { set: fn() -> Unit }\nfn mk() = {\n mut cell = fn() => 0\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n handle Set { set => { cell = boom } }\n perform Set.set()\n 1\n}", "The assignment to `cell` stores `h`"),
    ("a new cell", "fn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n mut cell = boom\n 1\n}\n", "The `mut` binding `cell` holds `h`"),
    ("a task", "fn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n await(spawn boom())\n}\n", "The `spawn` uses `h`"),
    ("C", "extern fn later(f: fn() -> int) -> int ![]\nfn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n later(boom)\n}\n", "The C callback passes `h`"),
    ("a second handle", "fn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n handle h { die _m => 2 }\n boom()\n}\n", "`h` is a capability, so only the `handle E as h`"),
];

#[test]
fn nothing_keeps_a_capability_until_its_handle_has_ended() {
    for (name, body, reason) in HIDING_PLACES {
        refused(name, Default, &format!("{FAIL}{body}"), &[reason]);
    }
}

#[test]
fn a_capability_is_free_to_use_inside_its_handle() {
    let inside = [
        ("in a closure", "fn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n wrapAdd(boom(), 1)\n}\nprint(\"${mk()}\")"),
        ("passed down", "fn spend(c: instance Fail) -> int = perform c.die(\"x\")\nfn mk() = {\n handle Fail as h { die _m => 1 }\n spend(h)\n}\nprint(\"${mk()}\")"),
        ("in a list that is used up", "fn mk() = {\n handle Fail as h { die _m => 1 }\n let boom = fn() => perform h.die(\"x\")\n match [boom] { [f, ..._] => f()\n _ => 0 }\n}\nprint(\"${mk()}\")"),
    ];
    for (name, body) in inside {
        accepted(name, Default, &format!("{FAIL}{body}"));
    }
}
