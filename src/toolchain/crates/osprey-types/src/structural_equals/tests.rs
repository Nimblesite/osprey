//! [BUILTIN-STRUCTURAL-EQUALS]: which types `structuralEquals` may walk. The
//! accepted types come from the spec table (scalars, records, unions, lists,
//! maps); the rejected ones are the parts whose equality is not decided.
use crate::testutil::{bad_with, ok};

const FN_FIELD: &str = "}` cannot be compared with `structuralEquals`, because the field `onClick` is a function, which has no equality. Compare the fields that do have equality instead.";
const FN_ELEMENT: &str = "`List<(t8) -> t8>` cannot be compared with `structuralEquals`, because a list element is a function, which has no equality. Compare the fields that do have equality instead.";
const FN_VALUE: &str = "`Map<string, (t9) -> t9>` cannot be compared with `structuralEquals`, because a map value is a function, which has no equality. Compare the fields that do have equality instead.";
const HANDLE: &str = ">` cannot be compared with `structuralEquals`, because it is a runtime handle, which has no equality. Compare the fields that do have equality instead.";
const ANY: &str = "`any` cannot be compared with `structuralEquals`, because it is `any`, which has no equality. Compare the fields that do have equality instead.";
const RESULT: &str = "`Result<int, t11>` cannot be compared with `structuralEquals`, because it is a `Result`, which has no equality. Compare the fields that do have equality instead.";

#[test]
fn scalars_have_decided_equality() {
    ok("let a = structuralEquals(1, 2)\n\
        let b = structuralEquals(\"x\", \"y\")\n\
        let c = structuralEquals(true, false)\n\
        let d = structuralEquals(0.5, 0.25)\n\
        let e = structuralEquals(sqrt(-1.0), sqrt(-1.0))\n");
}

#[test]
fn records_and_nested_records_have_decided_equality() {
    ok("type Route = { tab: string, depth: int }\n\
        type Box = { inner: Route, live: bool }\n\
        let a = structuralEquals(Route { tab: \"home\", depth: 1 }, Route { tab: \"home\", depth: 1 })\n\
        let b = structuralEquals(Box { inner: Route { tab: \"a\", depth: 2 }, live: true },\
                                 Box { inner: Route { tab: \"a\", depth: 2 }, live: true })\n");
}

#[test]
fn unions_with_payloads_have_decided_equality() {
    ok(
        "type Shape = Dot | Circle { r: float } | Rect { w: int, h: int }\n\
        let a = structuralEquals(Circle { r: 1.0 }, Circle { r: 1.0 })\n\
        let b = structuralEquals(Dot, Rect { w: 1, h: 2 })\n",
    );
}

#[test]
fn lists_and_maps_have_decided_equality() {
    ok("type Route = { tab: string }\n\
        let a = structuralEquals([1, 2], [1, 2])\n\
        let b = structuralEquals([[1], [2]], [[1], [2]])\n\
        let c = structuralEquals(Map() |> mapSet(\"a\", 1), Map() |> mapSet(\"a\", 1))\n\
        let d = structuralEquals([Route { tab: \"a\" }], [Route { tab: \"a\" }])\n");
}

#[test]
fn a_recursive_tree_terminates() {
    ok(
        "type Tree = Leaf | Node { left: Tree, right: Tree, size: int }\n\
        let a = Node { left: Leaf, right: Node { left: Leaf, right: Leaf, size: 1 }, size: 2 }\n\
        let b = Node { left: Leaf, right: Node { left: Leaf, right: Leaf, size: 1 }, size: 2 }\n\
        let same = structuralEquals(a, b)\n",
    );
}

#[test]
fn a_generic_caller_is_checked_at_each_call_site() {
    ok("fn same(a, b) = structuralEquals(a, b)\n\
        let x = same(1, 2)\n\
        let y = same([\"a\"], [\"a\"])\n");
    bad_with(
        "type Widget = { onClick: fn(int) -> int }\n\
         fn same(a, b) = structuralEquals(a, b)\n\
         let w = Widget { onClick: fn(n) => n }\n\
         let x = same(w, w)\n",
        FN_FIELD,
    );
}

#[test]
fn a_function_field_is_rejected() {
    bad_with(
        "type Widget = { tab: string, onClick: fn(int) -> int }\n\
         let w = Widget { tab: \"home\", onClick: fn(n) => n }\n\
         let x = structuralEquals(w, w)\n",
        FN_FIELD,
    );
}

#[test]
fn a_list_of_functions_is_rejected() {
    bad_with(
        "let f = fn(n) => n\nlet x = structuralEquals([f], [f])\n",
        FN_ELEMENT,
    );
}

#[test]
fn a_map_of_functions_is_rejected() {
    bad_with(
        "let f = fn(n) => n\nlet m = Map() |> mapSet(\"go\", f)\n\
         let x = structuralEquals(m, m)\n",
        FN_VALUE,
    );
}

#[test]
fn a_fiber_is_rejected() {
    bad_with(
        "fn work(n) = n + 1\n\
         let a = spawn work(1)\n\
         let b = spawn work(1)\n\
         let x = structuralEquals(a, b)\n",
        HANDLE,
    );
}

#[test]
fn a_channel_is_rejected() {
    bad_with(
        "fn same(a, b) = match a {\n    Success { value: x } => match b {\n        Success { value: y } => structuralEquals(x, y)\n        Failure { error: message } => false\n    }\n    Failure { error: message } => false\n}\nprint(toString(same(Channel(1), Channel(1))))\n",
        HANDLE,
    );
}

#[test]
fn any_is_rejected() {
    bad_with(
        "let a: any = 1\nlet b: any = 2\nlet x = structuralEquals(a, b)\n",
        ANY,
    );
}

#[test]
fn a_result_is_rejected() {
    bad_with(
        "let a = Success { value: 1 }\nlet b = Success { value: 2 }\n\
         let x = structuralEquals(a, b)\n",
        RESULT,
    );
}

#[test]
fn the_diagnostic_names_the_compared_type() {
    bad_with(
        "type Widget = { onClick: fn(int) -> int }\n\
         let w = Widget { onClick: fn(n) => n }\n\
         let x = structuralEquals(w, w)\n",
        "`{ onClick: (int) -> int }` cannot be compared with `structuralEquals`, because the field `onClick` is a function, which has no equality. Compare the fields that do have equality instead.",
    );
}
