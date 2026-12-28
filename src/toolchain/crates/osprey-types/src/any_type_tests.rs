//! Assertions for [TYPE-ANY-OFF]: every written type that names `any` is
//! reported once, at its line, in every flavor, and nothing else is.

use crate::{any_types, ANY_TYPE};
use osprey_syntax::Flavor;

fn lines(flavor: Flavor, source: &str) -> Vec<u32> {
    crate::lint_test_support::warned(flavor, source, any_types, ANY_TYPE)
        .into_iter()
        .map(|(message, line)| {
            assert!(message.starts_with("This type uses `any`,"), "{message}");
            line
        })
        .collect()
}

#[test]
fn every_place_a_type_can_be_written_is_reported() {
    for (source, expected) in [
        ("fn f(x: any) = 1\n", vec![1]),
        ("fn f(x: int) -> any = x\n", vec![1]),
        ("let a: any = 1\nlet b: List<any> = [a]\n", vec![1, 2]),
        ("fn f(g: (any) -> int) = g(1)\n", vec![1]),
        ("fn f(m: Map<string, any>) = 1\n", vec![1]),
        ("let f = fn(x: any) => 1\n", vec![1]),
        ("fn f(x) = match x { n: List<any> => 1 _ => 2 }\n", vec![1]),
        ("type Box = Box { size: int, held: any }\n", vec![1]),
        ("type Held = List<any>\n", vec![1]),
        ("extern fn f(x: any) -> int\n", vec![1]),
        ("effect Log {\n    put: fn(any) -> Unit\n}\n", vec![2]),
        ("module M {\n    fn f(x: any) = 1\n}\n", vec![2]),
        ("signature S {\n    fn f(x: any) -> int\n}\n", vec![2]),
    ] {
        assert_eq!(lines(Flavor::Default, source), expected, "{source}");
    }
}

#[test]
fn names_that_only_look_like_it_are_not() {
    let source = "type Row = Row { any: int, many: int, anyone: string }\nfn any_of(company: int) = company\nlet text = \"any\"\nfn show(x) = print(x)\n";
    assert_eq!(lines(Flavor::Default, source), Vec::<u32>::new());
}

#[test]
fn every_flavor_s_own_name_for_it_counts() {
    for (flavor, source) in [
        (Flavor::Ml, "f : any -> int\nf x = 1\n"),
        (
            Flavor::Python,
            "from typing import Any\ndef f(x: Any) -> int:\n    return 1\n",
        ),
        (
            Flavor::TypeScript,
            "function f(x: unknown): number { return 1; }\n",
        ),
        (
            Flavor::TypeScript,
            "function f(x: any): number { return 1; }\n",
        ),
        (Flavor::Dart, "int f(Object x) => 1;\n"),
        (Flavor::Dart, "int f(dynamic x) => 1;\n"),
    ] {
        assert_eq!(lines(flavor, source).len(), 1, "{flavor}: {source}");
    }
}
