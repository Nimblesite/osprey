//! Loops that no function's own recursion shows: through a function kept in a
//! `mut` cell, and through a type that holds functions of itself.
//! [ERR-DEADLINE], [EFFECTS-DIV-POSITIVITY]
use super::{accepted, refused};
use osprey_syntax::Flavor::Default;

/// `mk` claims to end. Its cell is given a function that reads the cell.
struct Cell {
    name: &'static str,
    declared: &'static str,
    first: &'static str,
    before: &'static str,
    set: &'static str,
    answer: &'static str,
}

const PLAIN: &str = "fn(k: int) => k";
const READS: &str = "let step = fn(k: int) => cell(k)";

const fn cell(
    name: &'static str,
    before: &'static str,
    set: &'static str,
    answer: &'static str,
) -> Cell {
    Cell {
        name,
        declared: "",
        first: PLAIN,
        before,
        set,
        answer,
    }
}

const fn held(
    name: &'static str,
    declared: &'static str,
    first: &'static str,
    before: &'static str,
    set: &'static str,
) -> Cell {
    Cell {
        name,
        declared,
        first,
        before,
        set,
        answer: "step(n)",
    }
}

const CELLS: &[Cell] = &[
    cell("a function written where the cell is set", "", "cell = fn(k: int) => cell(k)", "cell(n)"),
    cell("under another name", "", "let g = fn(k: int) => cell(k)\n cell = g", "cell(n)"),
    cell("made before the cell is set", READS, "cell = step", "cell(n)"),
    cell("called by its own name", READS, "cell = step", "step(n)"),
    cell("one function deeper", "let step = fn(k: int) => { let h = fn(j: int) => cell(j)\n h(k) }", "cell = step", "step(n)"),
    cell("read by another function", "let read = fn() => cell\n let step = fn(k: int) => { let g = read()\n g(k) }", "cell = step", "step(n)"),
    cell("on one path only", READS, "cell = if n > 0 { step } else { cell }", "step(n)"),
    cell("picked by a function", "let step = fn(k: int) => cell(k)\n let pick = fn() => step", "cell = pick()", "step(n)"),
    cell("called with a pipe", "let step = fn(k: int) => k |> cell", "cell = step", "n |> step"),
    cell("two cells in turn", "mut other = fn(k: int) => k\n let a = fn(k: int) => other(k)\n let b = fn(k: int) => cell(k)", "cell = a\n other = b", "a(n)"),
    held("wrapped by a function", "fn wrap(g: fn(int) -> int) = fn(k: int) => g(k)", PLAIN, "let step = wrap(fn(k: int) => cell(k))", "cell = step"),
    held("through a generic function", "fn same<T>(g: T) -> T = g", PLAIN, "let step = same(fn(k: int) => cell(k))", "cell = same(step)"),
    held("handed to a function that calls it", "fn go(f: fn(int) -> int, n: int) -> int = f(n)", PLAIN, "let step = fn(k: int) => go(cell, k)", "cell = step"),
    held("in a list", "", "[fn(k: int) => k]", "let step = fn(k: int) => match cell { [g, ..._] => g(k)\n _ => 0 }", "cell = [step]"),
    held("in a list made before", "", "[fn(k: int) => k]", "let step = fn(k: int) => match cell { [g, ..._] => g(k)\n _ => 0 }\n let box = [step]", "cell = box"),
    held("in a record", "type F = { f: fn(int) -> int ![] }", "F { f: fn(k: int) => k }", "let step = fn(k: int) => cell.f(k)", "cell = F { f: step }"),
];

fn with_cell(cell: &Cell) -> String {
    format!(
        "effect S {{ set: fn() -> Unit }}\n{}\nfn mk(n: int) -> int ![] = {{\n mut cell = {}\n {}\n handle S {{ set => {{ {} }} }}\n perform S.set()\n {}\n}}\n",
        cell.declared, cell.first, cell.before, cell.set, cell.answer
    )
}

#[test]
fn a_loop_through_a_cell_is_never_called_finite() {
    for cell in CELLS {
        refused(
            cell.name,
            Default,
            &with_cell(cell),
            &["Osprey cannot prove that `mk` terminates"],
        );
    }
    let handed = "effect S { set: fn(fn(int) -> int) -> Unit\n call: fn(int) -> int }\nfn main() = {\n mut cell = fn(n: int) => n\n handle S { set g => { cell = g }\n call n => cell(n) }\n perform S.set(fn(n: int) => perform S.call(n))\n print(\"${perform S.call(1)}\")\n}";
    refused(
        "handed to the arm that sets the cell",
        Default,
        handed,
        &["The handler arm `S.call` may run forever"],
    );
}

#[test]
fn a_cell_that_cannot_reach_itself_stays_finite() {
    let calm = [
        cell(
            "another plain function",
            "",
            "cell = fn(k: int) => wrapAdd(k, 1)",
            "cell(n)",
        ),
        Cell {
            first: "1",
            ..cell("a number", "", "cell = wrapAdd(cell, n)", "cell")
        },
        cell(
            "a function of another value",
            "let base = 3",
            "cell = fn(k: int) => wrapAdd(k, base)",
            "cell(n)",
        ),
    ];
    for cell in &calm {
        accepted(cell.name, Default, &with_cell(cell));
    }
}

/// Types that hold a function of themselves, each taken round once.
const TYPES: &[(&str, &str)] = &[
    ("a record", "type Fix = { u: fn(Fix) -> int ![] }\nfn go(f: Fix) -> int ![] = f.u(f)"),
    ("a case of a union", "type D = L { f: fn(D) -> D } | N\nfn go(a: D, b: D) -> D = match a {\n L { f } => f(b)\n N => N\n}\nlet w = L { f: fn(x: D) => go(x, x) }\nlet r = spawn go(w, w)"),
    ("two records in turn", "type A = { f: fn(B) -> int ![] }\ntype B = { a: A }\nfn go(a: A) -> int ![] = a.f(B { a: a })"),
    ("a record in a list", "type A = { f: fn(List<A>) -> int ![] }\nfn go(a: A) -> int ![] = a.f([a])"),
    ("a record in a Result", "type A = { f: fn(Result<A, string>) -> int ![] }\nfn go(a: A) -> int ![] = a.f(Success { value: a })"),
    ("a function that returns a function of it", "type A = { f: fn(int) -> fn(A) -> int ![] }\nfn go(a: A) -> int ![] = {\n let g = a.f(1)\n g(a)\n}"),
    ("anything", "type A = { f: fn(any) -> int ![] }\nfn go(a: A) -> int ![] = a.f(a)"),
    ("a generic record at itself", "type Nest<X> = { step: fn(X) -> int ![] }\ntype Knot = { n: Nest<Knot> }\nfn go(k: Knot) -> int ![] = k.n.step(k)"),
    ("anything inside another record", "type Box = { v: any }\ntype A = { f: fn(Box) -> int ![] }\nfn go(a: A) -> int ![] = a.f(Box { v: a })"),
    ("a generic name for a function", "type Step<X> = fn(X) -> int\ntype Knot = { n: Step<Knot> }\nfn go(k: Knot) -> int ![] = k.n(k)"),
    ("a generic record taken apart", "type Nest<X> = { step: fn(X) -> int ![] }\ntype Knot = { n: Nest<Knot> }\nfn go(k: Knot) -> int ![] = match k.n {\n { step } => step(k)\n}"),
    ("a generic record handed on", "type Nest<X> = { step: fn(X) -> int ![] }\ntype Knot = { n: Nest<Knot> }\ntype Runs = { run: fn(Knot) -> int ![] }\nfn go(r: Runs, k: Knot) -> int ![] = r.run(k)"),
    ("a generic record that swaps its parameters", "type Swap<X, Y> = { step: fn(X) -> int ![], turn: fn() -> Swap<Y, X> ![] }\ntype Knot = { s: Swap<int, Knot> }\ntype Runs = { run: fn(Knot) -> int ![] }\nfn go(r: Runs, k: Knot) -> int ![] = r.run(k)"),
    ("an erased value that is a function", "fn go(g: any) -> int = match g {\n h: fn(any) -> int => h(g)\n _ => 0\n}\nlet r = spawn go(go)"),
];

#[test]
fn a_loop_through_a_type_is_never_called_finite() {
    let reasons = &[
        "Osprey cannot prove that",
        "may run forever",
        "unproven effects",
    ];
    for (name, source) in TYPES {
        refused(name, Default, source, reasons);
    }
    accepted(
        "a record of plain functions",
        Default,
        "type P = { u: fn(int) -> int ![] }\nfn go(p: P) -> int ![] = p.u(p.u(1))",
    );
    accepted("a type that holds itself and no function", Default, "type T = Leaf | Node { l: T, r: T }\nfn size(t: T) -> int ![] = match t {\n Leaf => 1\n Node { l, r } => wrapAdd(size(l), size(r))\n}");
}
