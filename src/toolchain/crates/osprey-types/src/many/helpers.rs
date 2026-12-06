//! The declarations a lowered program runs on, written as Osprey source: the
//! step type (finished, or one request carrying its continuation), sequencing,
//! finalization, re-entry of direct handlers, and one answering function per
//! captured effect.
//!
//! The list walks (`__manyFoldList` and the three built on it) are the step
//! forms of the list builtins, so a callback handed to `foldList`, `mapList`,
//! `filterList` or `forEachList` may make a captured request.
//!
//! A continuation is the `k` field of a request: an ordinary closure. `drop`
//! runs the finalizers of a continuation nobody resumes
//! ([EFFECTS-FINALIZATION], [MULTI-COST-ABORT]).

use super::build::{handle_name, request_name, HELPER_LINE_BASE};
use super::facts::Facts;
use super::table::{Effect, Op, Table};
use crate::TypeError;
use osprey_ast::Program;
use std::fmt::Write as _;

/// Declarations every lowered program shares. `__manyRun` reads the value of
/// a step the source proof shows is finished; were a request ever left in one,
/// `Many__Open.request` has no handler, so it stops at the backend's own
/// unhandled-request guard instead of inventing a value.
const FIXED: &str = "effect Many__Open<a> {
    request: fn() -> a
}

effect Many__Mark {
    replayable settle: fn() -> Unit
    replayable settled: fn() -> bool
}

fn __manyUnit() = {
    let nothing = 0
}

fn __manyBoth(first, second) = {
    let ignored = first()
    second()
}

fn __manySettling(again, x) = {
    perform Many__Mark.settle()
    again(x)
}

fn __manyDropUnsettled(drop) = match perform Many__Mark.settled() {
    true => 0
    false => {
        perform Many__Mark.settle()
        drop()
    }
}

fn __manyAnswer(arm, again, drop) = {
    mut settled = false
    let install = fn(thunk) => {
        handle Many__Mark {
            settle => { settled = true }
            settled => settled
        }
        thunk()
    }
    let outcome = __manyReinstall(install, fn() => arm(fn(x) => __manySettling(again, x)))
    match settled {
        true => outcome
        false => __manyFinally(outcome, fn() => install(fn() => __manyDropUnsettled(drop)))
    }
}

fn __manyFoldList(items, seed, step) = match items {
    [] => Many__Done { value: seed }
    [head, ...tail] => __manyBind(step(seed, head), fn(next) => __manyFoldList(tail, next, step))
}

fn __manyMapList(items, step) = __manyFoldList(items, [], fn(mapped, item) =>
    __manyBind(step(item), fn(value) => Many__Done { value: listAppend(mapped, value) }))

fn __manyFilterList(items, keep) = __manyFoldList(items, [], fn(kept, item) =>
    __manyBind(keep(item), fn(wanted) => Many__Done { value: match wanted {
        true => listAppend(kept, item)
        false => kept
    } }))

fn __manyForEachList(items, step) = __manyFoldList(items, __manyUnit(), fn(done, item) =>
    __manyBind(step(item), fn(ignored) => Many__Done { value: done }))

fn __manyForce(step) = match step {
    Many__Jump { thunk } => __manyForce(thunk())
    _ => step
}

fn __manyRun(step) = match __manyForce(step) {
    Many__Done { value } => value
    _ => perform Many__Open.request()
}
";

/// A captured effect with type parameters has no single request layout yet.
pub(super) fn generic_errors(table: &Table<'_>, facts: &Facts) -> Vec<TypeError> {
    captured(table, facts)
        .filter(|(_, effect)| effect.generic)
        .map(|(name, effect)| {
            TypeError::new(format!(
                "effect `{name}` has type parameters and its continuation is captured by a `many` \
region; a captured effect needs one request layout, so declare `{name}` without type parameters"
            ))
            .with_pos(effect.position)
        })
        .collect()
}

fn captured<'t>(
    table: &'t Table<'_>,
    facts: &'t Facts,
) -> impl Iterator<Item = (&'t String, &'t Effect)> {
    table
        .effects
        .iter()
        .filter(|(name, _)| facts.captured.contains(*name))
}

/// Put the helper declarations in front of the lowered program.
pub(super) fn attach(program: &mut Program, table: &Table<'_>, facts: &Facts) {
    let mut helpers = osprey_syntax::parse_program(&source(table, facts)).program;
    osprey_ast::span::offset_program(&mut helpers, HELPER_LINE_BASE);
    helpers.statements.append(&mut program.statements);
    program.statements = helpers.statements;
}

/// One request variant: its constructor name and payload field names.
struct Request {
    ctor: String,
    fields: Vec<String>,
}

impl Request {
    fn of(effect: &str, op: &Op) -> Self {
        Self {
            ctor: format!("Many__Ask_{effect}_{}", op.name),
            fields: (0..op.params.len()).map(|i| format!("a{i}")).collect(),
        }
    }

    /// `Ctor { a0, a1, k, drop }`.
    fn pattern(&self) -> String {
        let mut names = self.fields.clone();
        names.extend(["k".to_owned(), "drop".to_owned()]);
        format!("{} {{ {} }}", self.ctor, names.join(", "))
    }

    /// `Ctor { a0: a0, k: <k>, drop: <drop> }`.
    fn rebuilt(&self, k: &str, drop: &str) -> String {
        let mut fields: Vec<String> = self.fields.iter().map(|f| format!("{f}: {f}")).collect();
        fields.extend([format!("k: {k}"), format!("drop: {drop}")]);
        format!("{} {{ {} }}", self.ctor, fields.join(", "))
    }
}

fn requests(table: &Table<'_>, facts: &Facts) -> Vec<(String, Request)> {
    captured(table, facts)
        .flat_map(|(name, effect)| {
            effect
                .ops
                .iter()
                .map(move |op| (name.clone(), Request::of(name, op)))
        })
        .collect()
}

/// The helper source for this program's captured effects.
pub(super) fn source(table: &Table<'_>, facts: &Facts) -> String {
    let all = requests(table, facts);
    let mut out = String::from(FIXED);
    step_type(&mut out, table, facts);
    forwarding(
        &mut out,
        "__manyBind(step, next)",
        "__manyForce(step)",
        "next(value)",
        "Many__Jump { thunk: fn() => __manyBind(next_thunk(), next) }",
        &all,
        |request| request.rebuilt("fn(x) => __manyBind(k(x), next)", "drop"),
    );
    forwarding(
        &mut out,
        "__manyFinally(step, fin)",
        "step",
        "{\n        let ignored = fin()\n        Many__Done { value: value }\n    }",
        "Many__Jump { thunk: fn() => __manyFinally(next_thunk(), fin) }",
        &all,
        |request| {
            request.rebuilt(
                "fn(x) => __manyFinally(k(x), fin)",
                "fn() => __manyBoth(drop, fin)",
            )
        },
    );
    forwarding(
        &mut out,
        "__manyReinstall(install, thunk)",
        "install(thunk)",
        "Many__Done { value: value }",
        "Many__Jump { thunk: next_thunk }",
        &all,
        |request| request.rebuilt("fn(x) => __manyReinstall(install, fn() => k(x))", "drop"),
    );
    for (name, effect) in captured(table, facts) {
        requesters(&mut out, name, effect);
        answerer(&mut out, name, effect, &all);
    }
    out
}

fn step_type(out: &mut String, table: &Table<'_>, facts: &Facts) {
    out.push_str(
        "\ntype Many__Step<a> = Many__Done { value: a }\n    | Many__Jump { thunk: fn() -> Many__Step<a> }\n",
    );
    for (name, effect) in captured(table, facts) {
        for op in &effect.ops {
            let request = Request::of(name, op);
            let mut fields: Vec<String> = request
                .fields
                .iter()
                .zip(&op.params)
                .map(|(field, ty)| format!("{field}: {ty}"))
                .collect();
            fields.push(format!("k: fn({}) -> Many__Step<a>", op.result));
            fields.push("drop: fn() -> int".to_owned());
            writeln!(out, "    | {} {{ {} }}", request.ctor, fields.join(", ")).unwrap_or_default();
        }
    }
}

/// A function that passes a finished step to `finished` and re-wraps every
/// request so the same function meets the continuation's next step.
fn forwarding(
    out: &mut String,
    signature: &str,
    scrutinee: &str,
    finished: &str,
    jumped: &str,
    all: &[(String, Request)],
    rewrap: impl Fn(&Request) -> String,
) {
    writeln!(out, "\nfn {signature} = match {scrutinee} {{").unwrap_or_default();
    writeln!(out, "    Many__Done {{ value }} => {finished}").unwrap_or_default();
    writeln!(out, "    Many__Jump {{ thunk: next_thunk }} => {jumped}").unwrap_or_default();
    for (_, request) in all {
        writeln!(out, "    {} => {}", request.pattern(), rewrap(request)).unwrap_or_default();
    }
    out.push_str("}\n");
}

fn requesters(out: &mut String, name: &str, effect: &Effect) {
    for op in &effect.ops {
        let request = Request::of(name, op);
        writeln!(
            out,
            "\nfn {}({}) = {}",
            request_name(name, &op.name),
            request.fields.join(", "),
            request.rebuilt("fn(x) => Many__Done { value: x }", "fn() => 0")
        )
        .unwrap_or_default();
    }
}

fn answerer(out: &mut String, name: &str, effect: &Effect, all: &[(String, Request)]) {
    let arms: Vec<String> = effect
        .ops
        .iter()
        .map(|op| format!("arm_{}", op.name))
        .collect();
    let handle = handle_name(name);
    let again = format!(
        "Many__Jump {{ thunk: fn() => {handle}(k(x), ret, {}) }}",
        arms.join(", ")
    );
    writeln!(
        out,
        "\nfn {handle}(step, ret, {}) = match __manyForce(step) {{",
        arms.join(", ")
    )
    .unwrap_or_default();
    out.push_str("    Many__Done { value } => ret(value)\n");
    out.push_str("    Many__Jump { thunk } => Many__Jump { thunk: thunk }\n");
    for (owner, request) in all {
        let own = effect
            .ops
            .iter()
            .find(|op| owner == name && Request::of(name, op).ctor == request.ctor);
        let answer = match own {
            Some(op) => {
                let mut given = request.fields.clone();
                given.push("again".to_owned());
                format!(
                    "__manyAnswer(fn(again) => arm_{}({}), fn(x) => {again}, drop)",
                    op.name,
                    given.join(", ")
                )
            }
            None => request.rebuilt(&format!("fn(x) => {again}"), "drop"),
        };
        writeln!(out, "    {} => {answer}", request.pattern()).unwrap_or_default();
    }
    out.push_str("}\n");
}
