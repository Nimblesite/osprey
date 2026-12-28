//! Assertions for [TYPE-ANY-OFF]: every written type that names `any` is
//! reported at its line, in every flavor, and nothing else is. A declaration
//! whose types carry no place of their own is reported once.

use crate::{any_types, ANY_TYPE};
use osprey_syntax::Flavor;

const MESSAGE: &str = "This type uses `any`, which hides what the value is. Write the real type, or a union of the types it can be.";

fn lines(flavor: Flavor, source: &str) -> Vec<u32> {
    crate::lint_test_support::warned(
        flavor,
        source,
        |program| any_types(program, Flavor::Default),
        ANY_TYPE,
    )
    .into_iter()
    .map(|(message, line)| {
        assert_eq!(message, MESSAGE);
        line
    })
    .collect()
}

/// Every source in `cases` reports exactly its lines, and the same source with
/// `int` in place of each spelling in `names` reports none.
fn check(flavor: Flavor, names: &[&str], cases: &[(&str, &[u32])]) {
    for (template, expected) in cases {
        for name in names {
            let source = template.replace("ANY", name);
            assert_eq!(lines(flavor, &source), *expected, "{flavor}: {source}");
        }
        let int = if flavor == Flavor::TypeScript {
            "number"
        } else {
            "int"
        };
        let typed = template.replace("ANY", int);
        assert_eq!(
            lines(flavor, &typed),
            Vec::<u32>::new(),
            "{flavor}: {typed}"
        );
    }
}

#[test]
fn default_reports_every_place_a_type_can_be_written() {
    check(
        Flavor::Default,
        &["any"],
        &[
            ("fn f(x: ANY) = 1\n", &[1]),
            ("fn f(x: int) -> ANY = x\n", &[1]),
            ("fn f(x: ANY, y: ANY) -> ANY = x\n", &[1]),
            ("let a: ANY = 1\nlet b: List<ANY> = [a]\n", &[1, 2]),
            ("fn f(x: List<List<ANY>>) = 1\n", &[1]),
            ("fn f(x: Result<ANY, string>) = 1\n", &[1]),
            ("fn f(x: Result<int, ANY>) = 1\n", &[1]),
            ("fn f(g: fn(ANY) -> int) = 1\n", &[1]),
            ("fn f(g: fn(int) -> ANY) = 1\n", &[1]),
            ("fn f(g: fn(fn(ANY) -> int) -> int) = 1\n", &[1]),
            ("fn f(m: Map<string, ANY>) = 1\n", &[1]),
            (
                "fn g() = 1\n\nfn f() = {\n    let x: ANY = 1\n    2\n}\n",
                &[4],
            ),
            ("let f = fn(x: ANY) => 1\n", &[1]),
            ("fn f(x) = match x { n: List<ANY> => 1 _ => 2 }\n", &[1]),
            (
                "fn f(x) = match x {\n    Success { value } => 1\n    n: ANY => 2\n}\n",
                &[3],
            ),
            ("type Box = Box { size: int, held: ANY }\n", &[1]),
            ("type Box = { held: List<ANY> }\n", &[1]),
            ("type U = One { a: int } | Two { b: ANY }\n", &[1]),
            ("type Held = List<ANY>\n", &[1]),
            ("extern fn f(x: ANY) -> int\n", &[1]),
            ("extern fn f(x: int) -> ANY\n", &[1]),
            ("effect Log {\n    put: fn(ANY) -> Unit\n}\n", &[2]),
            (
                "effect Log {\n    put: fn(int) -> Unit\n    get: fn() -> ANY\n}\n",
                &[3],
            ),
            ("module M {\n    fn f(x: ANY) = 1\n}\n", &[2]),
            (
                "signature S {\n    fn f(x: ANY) -> int\n    fn g(x: int) -> ANY\n}\n",
                &[2, 3],
            ),
        ],
    );
}

#[test]
fn every_other_flavor_reports_its_own_names_for_it() {
    check(
        Flavor::Ml,
        &["any"],
        &[
            ("f : ANY -> int\nf x = 1\n", &[1]),
            ("f : int -> ANY\nf x = x\n", &[1]),
            ("f : List ANY -> int\nf x = 1\n", &[1]),
        ],
    );
    check(
        Flavor::Python,
        &["Any"],
        &[
            (
                "from typing import Any\ndef f(x: ANY) -> int:\n    return 1\n",
                &[2],
            ),
            (
                "from typing import Any\ndef f(x: int) -> ANY:\n    return x\n",
                &[2],
            ),
            (
                "from typing import Any\ndef f(x: list[ANY]) -> int:\n    return 1\n",
                &[2],
            ),
            (
                "from typing import Any\ndef f(x: dict[str, ANY]) -> int:\n    return 1\n",
                &[2],
            ),
            ("from typing import Any\nclass Box:\n    held: ANY\n", &[2]),
        ],
    );
    check(
        Flavor::TypeScript,
        &["any", "unknown"],
        &[
            ("function f(x: ANY): number { return 1; }\n", &[1]),
            ("function f(x: number): ANY { return x; }\n", &[1]),
            ("function f(x: ANY[]): number { return 1; }\n", &[1]),
            ("type Held = ANY[];\n", &[1]),
        ],
    );
    check(
        Flavor::Dart,
        &["dynamic", "Object"],
        &[
            ("int f(ANY x) => 1;\n", &[1]),
            ("ANY f(int x) => x;\n", &[1]),
            ("int f(List<ANY> x) => 1;\n", &[1]),
            ("int f(Map<String, ANY> x) => 1;\n", &[1]),
            (
                "int g() => 1;\n\nclass Held { final ANY item; const Held(this.item); }\n",
                &[3],
            ),
        ],
    );
}

#[test]
fn names_that_only_look_like_it_are_not() {
    for source in [
        "type Row = Row { any: int, many: int, anyone: string }\n",
        "type Row = { company: List<int> }\nfn any_of(company: int) = company\n",
        "let text = \"any\"\nfn show(x) = print(x)\n",
        "// any\nfn f(x) = x\n",
        "fn any(x: int) = x\nlet y = any(1)\n",
        "",
    ] {
        assert_eq!(
            lines(Flavor::Default, source),
            Vec::<u32>::new(),
            "{source}"
        );
    }
}
