//! The published site types of a `let`-generalized initializer resolve
//! through the one instantiation every later use of the binding agrees on
//! ([TYPE-GENERICS-APPLY], docs/specs/language/0004-TypeSystem.md).
//!
//! A `let` quantifies its unconstrained variables, so a lambda inside the
//! initializer keeps the quantified variable in its recorded type even though
//! `--check` settled it: the pinning argument belongs to a LATER call that
//! consumes the binding. Without the alias resolution, the backend saw a
//! still-generic closure and rejected a program the checker had accepted.

use crate::infer_program;
use osprey_syntax::parse_program;

/// One sidebar shape: `entries` generalizes over the row's action type and
/// only `rows`'s action argument settles it, after the lambda was inferred.
const SIDEBAR: &str = "\
type Action = Navigate
type Node<A> = Text { content: string }
type Row<A> = { rowKey: string, cell: Node<A> }
fn step<T, U>(out, items, f, index) = match listGet(items, index) {
    Success { item } => listAppend(out, f(item))
    Error { message: _ } => out
}
fn mapOver<T, U>(items, f) = range(0, length(items)) |> fold([], fn(out, index) => step(out, items, f, index))
fn label<A>(text) = Text { content: text }
fn entry<A>(key, cell) = Row { rowKey: key, cell: cell }
fn rows<A>(entries: List<Row<A>>, picked: A, extra: int) -> Node<A> = Text { content: \"${length(entries)}:${extra}\" }
fn view() = {
    let entries = mapOver([\"startup\", \"files\"], fn(key) => entry(key, label(key)))
    rows(entries, Navigate, 7)
}
fn main() = match view() { Text { content } => print(content) }
";

/// The lambda at 16:50 (`fn(key) => entry(key, label(key))`) and its `let`.
const LAMBDA_SITE: (u32, u32) = (13, 48);
const LET_SITE: (u32, u32) = (13, 4);

fn published(src: &str) -> crate::info::ProgramTypes {
    let parsed = parse_program(src);
    assert!(parsed.errors.is_empty(), "parse: {:?}", parsed.errors);
    infer_program(&parsed.program)
}

fn site_types(table: &crate::info::SiteTable, site: (u32, u32)) -> Vec<String> {
    table
        .iter()
        .filter(|((line, column), _)| (*line, *column) == site)
        .map(|(_, ty)| ty.to_string())
        .collect()
}

#[test]
fn a_lambda_in_a_let_initializer_publishes_its_only_use_s_instantiation() {
    let types = published(SIDEBAR);
    assert_eq!(
        site_types(&types.lambdas, LAMBDA_SITE),
        ["(string) -> { cell: Node<Action>, rowKey: string }"],
        "the closure's ABI must name the action type its only use pinned"
    );
    assert_eq!(
        site_types(&types.lets, LET_SITE),
        ["List<{ cell: Node<Action>, rowKey: string }>"],
        "the binding's published type carries the same resolution"
    );
}

#[test]
fn disagreeing_uses_leave_the_lambda_s_variable_open() {
    // `view(pick)` is generic, so the SAME lambda position serves two row
    // types; no single instantiation may be published for it.
    let two = SIDEBAR
        .replace("fn view() = {", "fn view(pick) = {")
        .replace("rows(entries, Navigate, 7)", "rows(entries, pick, 7)")
        .replace(
            "fn main() = match view() { Text { content } => print(content) }",
            "fn main() = {\n    let a = match view(Navigate) { Text { content } => content }\n    let b = match view(Restart) { Text { content } => content }\n    print(\"${a} ${b}\")\n}",
        );
    let types = published(&format!("type Reset = Restart\n{two}"));
    // The prepended `type Reset` shifts the sidebar down one line.
    let recorded = site_types(&types.lambdas, (LAMBDA_SITE.0 + 1, LAMBDA_SITE.1));
    assert_eq!(recorded.len(), 1, "one lambda site: {recorded:?}");
    let open = types.lambdas.iter().any(|((line, column), ty)| {
        (*line, *column) == (LAMBDA_SITE.0 + 1, LAMBDA_SITE.1) && crate::has_type_var(ty)
    });
    assert!(
        open,
        "two instantiations must not collapse to one: {recorded:?}"
    );
}

/// One shared lambda used directly at `bool` and through the generic
/// `firstOf` at `string` and `int`: the generic use is a different type at
/// each of its own instantiations, so it can never agree with the concrete
/// one, and pinning the lambda to `bool` would miscompile the other two.
#[test]
fn a_use_inside_a_generic_function_never_pins_the_lambda() {
    let types = published(
        "let boxIt = fn(x) => [x, x]\n\
         fn firstOf(v) = listGet(boxIt(v), 0)\n\
         fn main() = {\n\
             let a = firstOf(\"text\") ?: \"none\"\n\
             let b = firstOf(7) ?: 0\n\
             print(\"${a} ${toString(b)} ${toString(listLength(boxIt(true)))}\")\n\
         }\n",
    );
    let lambda = types
        .lambdas
        .iter()
        .find(|((line, _), _)| *line == 1)
        .map(|(_, ty)| ty.clone());
    assert!(
        lambda.as_ref().is_some_and(crate::has_type_var),
        "the shared lambda must stay generic: {lambda:?}"
    );
}

/// What each call binds in the body that it instantiates.
fn instances(types: &crate::info::ProgramTypes) -> Vec<crate::site_applications::Bindings> {
    let calls = types.call_bindings.values();
    calls.map(|call| types.applications.settled(call)).collect()
}

/// The types of the lambda `same` in each instance of `both`, whose body is `calls`.
fn types_of_same(calls: &str) -> std::collections::BTreeSet<String> {
    let types = published(&format!(
        "fn both(a) = {{\n    let same = fn(x) => x\n    \"{calls}\"\n}}\nprint(both(\"w\"))\n"
    ));
    let instances = instances(&types);
    instances
        .iter()
        .map(|call| types.specialized(call, Some("both")))
        .flat_map(|types| site_types(&types.lambdas, (2, 15)))
        .collect()
}

/// Each instance of `both` calls `same` at its own type and at `int`, so the
/// lambda has no single type in it ([TYPE-GENERICS-FN]). It was published as
/// `(string) -> string` for `both("w")`, and read the 3 as an address (#995).
#[test]
fn a_lambda_used_at_two_types_in_one_instance_has_neither() {
    let own = "(string) -> string";
    assert!(
        types_of_same("${same(a)}").contains(own),
        "one type is its own"
    );
    for calls in ["${same(a)} ${same(3)}", "${same(3)} ${same(a)}"] {
        let found = types_of_same(calls);
        assert!(
            !found.is_empty() && !found.contains(own),
            "{calls}: {found:?}"
        );
    }
}

/// A call binds no variable of the functions that its body calls: `shown("s")`
/// in `through([7])` was read at `List<int>` (#995). A call of a second name
/// goes straight to the function, and does bind its variables.
#[test]
fn a_call_leaves_the_variables_of_other_functions_to_their_own_calls() {
    let types = published(concat!(
        "fn shown(a) = \"${a}\"\n",
        "let named = shown\n",
        "fn through(b) = {\n    let r = fn(x) => shown(x)\n    \"${r(b)} ${shown(\"s\")}\"\n}\n",
        "print(through([7]))\n",
        "print(named(2.5))\n",
    ));
    let (shown, through) = (
        own_variable(&types, "shown"),
        own_variable(&types, "through"),
    );
    let binds = |var, to: &str, also| {
        let calls = instances(&types).into_iter();
        calls
            .filter(|call| call.get(&var).is_some_and(|ty| ty.to_string() == to))
            .any(|call| call.contains_key(&also))
    };
    assert!(
        binds(through, "List<int>", through),
        "the call is published"
    );
    assert!(
        !binds(through, "List<int>", shown),
        "`shown` has its own calls"
    );
    assert!(binds(shown, "string", shown), "the direct call");
    assert!(binds(shown, "float", shown), "the second name");
}

/// The type variable of the one parameter of `function`.
fn own_variable(types: &crate::info::ProgramTypes, function: &str) -> crate::ty::VarId {
    match types.param_types(function) {
        Some([crate::ty::Type::Var(var)]) => *var,
        other => panic!("`{function}` takes one open type: {other:?}"),
    }
}
