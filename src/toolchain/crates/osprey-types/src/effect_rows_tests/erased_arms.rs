//! A function a type arm takes out of an `any` is charged for what it performs
//! ([EFFECTS-FIELD-ROWS], [TYPE-ANY-REIFIED]), whether its row is written on the
//! field that holds it or has to be followed back to where it was built.
use super::{assert_accepted, assert_rejected_with};

const LOG: &str = "effect Log { write: fn(string) -> Unit }\n";
const FUNCTIONS: &str =
    "fn quiet(x: int) -> int = x\nfn noisy(x: int) -> int = { perform Log.write(\"hi\")\n x }\n";
const UNHANDLED: &str = "Nothing handles `Log.write` at program entry";

/// Each way to hold a function behind an `any`: the declarations, the arm that
/// calls it, and the value, with `F` for the function.
const HELD: [(&str, &str, &str, &str); 9] = [
    (
        "own field",
        "type Node = { item: any, run: fn(int) -> int }",
        "n: Node => n.run(1)",
        "Node { item: 1, run: F }",
    ),
    (
        "a record in a field",
        "type Inner = { run: fn(int) -> int }\ntype Node = { item: any, inner: Inner }",
        "n: Node => n.inner.run(1)",
        "Node { item: 1, inner: Inner { run: F } }",
    ),
    (
        "the any of a field",
        "type Node = { item: any }",
        "n: Node => match n.item {\n f: fn(int) -> int => f(1)\n _ => 0\n }",
        "Node { item: F }",
    ),
    (
        "a record in the any of a field",
        "type Inner = { run: fn(int) -> int }\ntype Node = { item: any }",
        "n: Node => match n.item {\n i: Inner => i.run(1)\n _ => 0\n }",
        "Node { item: Inner { run: F } }",
    ),
    (
        "a list in a field",
        "type Inner = { run: fn(int) -> int }\ntype Node = { items: List<Inner> }",
        "n: Node => match n.items {\n [i, ...rest] => i.run(1)\n [] => 0\n }",
        "Node { items: [Inner { run: F }] }",
    ),
    (
        "a generic record",
        "type Box<T> = { item: T, run: fn(int) -> int }",
        "n: Box<int> => n.run(1)",
        "Box { item: 1, run: F }",
    ),
    (
        "one variant of a union",
        "type Node = Full { run: fn(int) -> int } | Bare { item: any }",
        "n: Node => match n {\n Full { run } => run(1)\n Bare { item } => 0\n }",
        "Full { run: F }",
    ),
    ("the function itself", "", "f: fn(int) -> int => f(1)", "F"),
    (
        "a second arm",
        "type Plain = { item: any }\ntype Node = { run: fn(int) -> int }",
        "p: Plain => 0\n n: Node => n.run(1)",
        "Node { run: F }",
    ),
];

fn program(types: &str, arm: &str, value: &str, main: &str) -> String {
    format!("{LOG}{types}\n{FUNCTIONS}fn go(v: any) -> int = match v {{\n {arm}\n _ => 0\n}}\nfn main() = {main}\n", main = main.replace("GO", &format!("go({value})")))
}

#[test]
fn an_unwritten_row_is_followed_to_the_function_behind_the_any() {
    for (name, types, arm, value) in HELD {
        let with = |function: &str, main: &str| {
            program(
                types,
                arm,
                &value
                    .replace('F', function)
                    .replace(&format!("{function}ull"), "Full"),
                main,
            )
        };
        println!("{name}");
        assert_accepted(&with("quiet", "print(toString(GO))"));
        assert_rejected_with(&with("noisy", "print(toString(GO))"), &[UNHANDLED]);
        assert_accepted(&with(
            "noisy",
            "{\n handle Log { write m => print(m) }\n print(toString(GO))\n}",
        ));
    }
}

/// A walk that calls itself for each way down, and the row its function field
/// is written with.
fn walk(row: &str) -> String {
    format!(
        "{LOG}type Node = {{ left: any, right: any, items: List<any>, run: fn(int) -> int ![{row}] }}
fn walk(v: any) -> int = match v {{
    n: Node => satAdd(n.run(1), satAdd(walk(n.left), satAdd(walk(n.right), inside(n.items))))
    items: List<any> => inside(items)
    x: int => x
    _ => 0
}}
fn inside(items: List<any>) -> int = match items {{
    [first, ...rest] => satAdd(walk(first), inside(rest))
    [] => 0
}}
fn leaf(x: int) -> Node = Node {{ left: x, right: \"a\", items: [x, satAdd(x, 1)], run: fn(y) => y }}
fn tree(depth: int) -> any = match depth < 1 {{
    true => leaf(depth)
    false => Node {{ left: tree(satSub(depth, 1)), right: leaf(2), items: [leaf(3)], run: fn(y) => satAdd(y, depth) }}
}}
"
    )
}

/// A written row is all that a function taken out of nested data is charged
/// with. That the checker answers at once for a walk with many ways down is held
/// by `examples/clojure/describe.clj`, over which it once took minutes.
#[test]
fn a_walk_down_nested_data_is_charged_by_the_written_row() {
    assert_accepted(&format!(
        "{}fn main() = print(toString(walk(tree(3))))\n",
        walk("")
    ));
    let logged = walk("Log");
    assert_rejected_with(
        &format!("{logged}fn main() = print(toString(walk(tree(3))))\n"),
        &[UNHANDLED],
    );
    assert_accepted(&format!(
        "{logged}fn main() = {{\n handle Log {{ write m => print(m) }}\n print(toString(walk(tree(3))))\n}}\n"
    ));
}
