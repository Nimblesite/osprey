//! Mutable-cell reads under ARC and compile-time ownership (OF-05,
//! [GC-ARC-PERCEUS], [MEM-OWNERSHIP-STATIC]).
//!
//! A handler-captured or file-scope `mut` cell holds one reference to its
//! current heap value, and any effectful call or reassignment can replace that
//! slot and free the previous value immediately. Under ARC, every managed cell
//! read pins a temporary reference in the enclosing frame so no projection,
//! argument, or match arm can dangle. Under compile-time ownership, any
//! borrowed managed value rooted in a mutable cell that crosses a match, call,
//! or later effectful operand is refused by the cell's name.

use super::ownership::Need;
use super::Entry;
use crate::builder::Codegen;
use crate::llty::Value;
use osprey_ast::{AstNode, Expr, InterpolatedPart, Stmt};
use std::collections::BTreeSet;

/// Whether `name` is a mutable cell whose heap value can be replaced and freed
/// in place while a borrow of it is live.
pub(crate) fn is_mutable_cell(cg: &Codegen, name: &str) -> bool {
    cg.cell_slots.contains_key(name) || crate::globals::is_cell(cg, name)
}

/// Pin a managed value just loaded from a mutable cell in the innermost ARC
/// frame so its value (and any fields or views projected from it) outlives the
/// entire enclosing statement, match, or call [GC-ARC-PERCEUS].
pub(crate) fn pin_cell_read(cg: &mut Codegen, value: &Value) {
    if super::is_gc_mode()
        || cg.ownership.on
        || cg.arc.elide_cell_pin()
        || !super::managed(cg, value)
    {
        return;
    }
    super::retain_val(cg, value);
    let ptr = super::as_i8ptr(cg, value);
    let slot = cg.hoist_arc_slot();
    cg.emit(format!("store i8* {ptr}, i8** {slot}"));
    if let Some(frame) = cg.arc.frames.last_mut() {
        frame.push(Entry {
            operand: String::new(),
            name: None,
            binding_scope: None,
            slot,
            pure_scalar: false,
            lent: false,
        });
    }
}

/// A `match` scrutinee (or fused `listGet`/`mapGet` element) borrowed from a
/// mutable cell needs a second owner under `--memory=ownership`, because any
/// arm can reach the handler that replaces and frees the cell.
pub(crate) fn hold_cell_scrutinee(cg: &mut Codegen, scrutinee: &Expr, disc: &Value) {
    if let Some(root) = borrowed_cell_name(cg, scrutinee, disc) {
        super::second_owner_of(cg, disc, Some(&root), Need::Shared);
    }
}

/// A borrowed managed value rooted in a mutable cell passed as a call or
/// `perform` argument needs a second owner under `--memory=ownership`, unless
/// the named callee is provably incapable of mutating that cell.
pub(crate) fn share_cell_argument(cg: &mut Codegen, argument: &Expr, value: &Value) {
    share_cell_argument_for(cg, None, argument, value);
}

/// [`share_cell_argument`] when the callee is a known named function.
pub(crate) fn share_cell_argument_for(
    cg: &mut Codegen,
    callee: Option<&str>,
    argument: &Expr,
    value: &Value,
) {
    if let Some(root) = borrowed_cell_name(cg, argument, value)
        && callee.is_none_or(|name| callee_can_mutate(cg, name, &root))
    {
        super::second_owner_of(cg, value, Some(&root), Need::Shared);
    }
}

/// Calling through a closure stored in a mutable cell borrows that cell's
/// environment across the call, which can reassign and free the cell.
pub(crate) fn share_cell_callee(cg: &mut Codegen, name: &str, value: &Value) {
    if is_mutable_cell(cg, name) && super::managed(cg, value) {
        super::second_owner_of(cg, value, Some(name), Need::Shared);
    }
}

/// Guard an already-evaluated borrowed operand rooted in a mutable cell when a
/// later sibling operand in the same expression can mutate that cell.
pub(crate) fn guard_cell_before_effect(
    cg: &mut Codegen,
    expr: &Expr,
    value: &Value,
    later: &[&Expr],
) {
    if !cg.ownership.on {
        return;
    }
    if let Some(root) = borrowed_cell_name(cg, expr, value)
        && later.iter().any(|next| may_mutate_cell(cg, next, &root))
    {
        super::second_owner_of(cg, value, Some(&root), Need::Shared);
    }
}

/// Whether `name` is a pure read-only builtin that cannot execute Osprey code
/// or mutate any cell.
fn is_pure_read_name(cg: &Codegen, name: &str) -> bool {
    let shadowed = cg.fn_params.contains_key(name)
        || cg.fn_defs.contains_key(name)
        || cg.lookup(name).is_some()
        || cg.lambda_def(name).is_some();
    !shadowed
        && (crate::expr::has_value_form(name)
            || matches!(name, "length" | "listLength" | "mapSize" | "isEmpty"))
}

fn is_fresh_owner(cg: &Codegen, value: &Value) -> bool {
    let root = super::aliases::root(cg, &value.operand);
    cg.arc
        .frames
        .iter()
        .flatten()
        .any(|e| e.operand == root && !e.lent)
}

fn borrowed_cell_name(cg: &Codegen, expr: &Expr, value: &Value) -> Option<String> {
    if !cg.ownership.on || !super::managed(cg, value) || is_fresh_owner(cg, value) {
        return None;
    }
    let mut names = BTreeSet::new();
    value_free_idents(expr, &mut names);
    names.into_iter().find(|name| is_mutable_cell(cg, name))
}

fn value_free_idents(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Identifier(name) => {
            let _ = out.insert(name.clone());
        }
        Expr::Lambda { .. } | Expr::Block { value: None, .. } => {}
        Expr::Block { value: Some(v), .. } => value_free_idents(v, out),
        Expr::Match { arms, .. } => {
            for arm in arms {
                value_free_idents(&arm.body, out);
            }
        }
        Expr::FieldAccess { target, .. } | Expr::Index { target, .. } => {
            value_free_idents(target, out);
        }
        Expr::TypeApply { function, .. } => value_free_idents(function, out),
        Expr::Mask { body, .. } | Expr::Handler { body, .. } => value_free_idents(body, out),
        Expr::Update { record, fields } => {
            let _ = out.insert(record.clone());
            for field in fields {
                value_free_idents(&field.value, out);
            }
        }
        Expr::TypeConstructor { fields, .. } | Expr::Object(fields) => {
            for field in fields {
                value_free_idents(&field.value, out);
            }
        }
        Expr::List(items, _) => {
            for item in items {
                value_free_idents(item, out);
            }
        }
        Expr::Map(entries) => {
            for entry in entries {
                value_free_idents(&entry.value, out);
            }
        }
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => {
            value_free_idents(function, out);
            for arg in arguments {
                value_free_idents(arg, out);
            }
            for named in named_arguments {
                value_free_idents(&named.value, out);
            }
        }
        Expr::MethodCall {
            target,
            arguments,
            named_arguments,
            ..
        } => {
            value_free_idents(target, out);
            for arg in arguments {
                value_free_idents(arg, out);
            }
            for named in named_arguments {
                value_free_idents(&named.value, out);
            }
        }
        Expr::Pipe { left, right } | Expr::Binary { left, right, .. } => {
            value_free_idents(left, out);
            value_free_idents(right, out);
        }
        Expr::InterpolatedStr(parts) => {
            for part in parts {
                if let InterpolatedPart::Expr(inner) = part {
                    value_free_idents(inner, out);
                }
            }
        }
        Expr::Unary { operand, .. } => value_free_idents(operand, out),
        _ => osprey_ast::freevars::free_idents(expr, out),
    }
}

fn callee_can_mutate(cg: &Codegen, callee: &str, cell: &str) -> bool {
    if is_pure_read_name(cg, callee) {
        return false;
    }
    if cg.lookup(callee).is_some() || cg.lambda_def(callee).is_some() {
        return true;
    }
    if let Some((_, body, _)) = cg.fn_defs.get(callee)
        && !ast_may_mutate(cg, AstNode::Expression(body), None)
    {
        return false;
    }
    if crate::globals::is_cell(cg, cell) {
        return true;
    }
    let Some(req) = cg.prog.function_effects.get(callee) else {
        return true;
    };
    req.unresolved_callbacks
        || req.unresolved_instances
        || !req.runtime_builtins.is_empty()
        || !req
            .operations
            .iter()
            .all(|op| crate::effects::is_arith_operation(op) || op == "div")
}

fn may_mutate_cell(cg: &Codegen, expr: &Expr, cell: &str) -> bool {
    ast_may_mutate(cg, AstNode::Expression(expr), Some(cell))
}

fn callee_ident(mut expr: &Expr) -> Option<&str> {
    while let Expr::TypeApply { function, .. } = expr {
        expr = function;
    }
    match expr {
        Expr::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}

fn ast_may_mutate(cg: &Codegen, node: AstNode<'_>, cell: Option<&str>) -> bool {
    let mutates_here = match node {
        AstNode::Statement(Stmt::Assignment { .. })
        | AstNode::Expression(
            Expr::Perform { .. }
            | Expr::MethodCall { .. }
            | Expr::Resume(_)
            | Expr::Spawn { .. }
            | Expr::Yield(_)
            | Expr::Await(_)
            | Expr::Send { .. }
            | Expr::Recv(_),
        ) => true,
        AstNode::Expression(Expr::Handler { .. }) => cell.is_none(),
        AstNode::Expression(Expr::Lambda { .. }) => return false,
        AstNode::Expression(Expr::Call { function, .. }) => {
            !callee_ident(function).is_some_and(|name| {
                cell.map_or_else(
                    || is_pure_read_name(cg, name),
                    |c| !callee_can_mutate(cg, name, c),
                )
            })
        }
        _ => false,
    };
    if mutates_here {
        return true;
    }
    let mut found = false;
    node.for_each_child(|child| {
        if !found {
            found = ast_may_mutate(cg, child, cell);
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use crate::arc::with_thread_ownership;
    use crate::error::CodegenError;

    #[test]
    fn tracing_gc_reads_mutable_cells_without_arc_pins() {
        let source = "effect Reset { reset: fn() -> Unit }\n\
                      mut cell = \"initial\"\n\
                      fn readReset(s: string) -> int !Reset = { perform Reset.reset()\n length(s) }\n\
                      fn probe() -> int !Reset = readReset(cell)\n\
                      fn run() = { handle Reset { reset => { cell = \"next\" } }\n probe() }\n\
                      print(toString(run()))\n";
        let parsed = osprey_syntax::parse_program_for_path("gc_cell.osp", source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let compile = || crate::compile_program(&parsed.program).expect("cell read compiles");
        let arc = compile();
        let gc = crate::arc::with_thread_gc_mode(compile);
        for (ir, pins) in [(&arc, true), (&gc, false)] {
            let (_, body) = ir.split_once("@probe(").expect("probe");
            let (body, _) = body.split_once("\n}").expect("probe end");
            assert!(
                body.contains("call i64 @readReset("),
                "the read still calls readReset across the effect: {body}"
            );
            assert_eq!(body.contains("call void @osp_retain("), pins, "{body}");
            assert_eq!(body.contains("call void @osp_release("), pins, "{body}");
        }
    }

    const PRELUDE: &str = "\
effect Reset { reset: fn() -> Unit }\n\
effect Pass { pass: fn(List<string>) -> string }\n\
type Inner = { items: List<string>, label: string }\n\
type Outer = { nested: Inner, items: List<string>, label: string, count: int, entries: Map<string, string> }\n\
fn doReset() -> Unit !Reset = perform Reset.reset()\n\
fn makeStrs(n: int, p: string) -> List<string> = match n <= 0 {\n\
    true => []\n\
    false => listAppend(makeStrs(wrapSub(n, 1), p), p + toString(n))\n\
}\n\
fn makeOuter(p: string, n: int) -> Outer = Outer {\n\
    nested: Inner { items: makeStrs(n, p), label: p + \"N\" },\n\
    items: makeStrs(n, p),\n\
    label: p + \"L\",\n\
    count: n,\n\
    entries: mapSet(Map(), \"k\", p + \"V\")\n\
}\n\
fn resetStr(s: string) -> string !Reset = { doReset()\n s }\n\
fn resetZero() -> int !Reset = { doReset()\n 0 }\n\
fn readReset(xs: List<string>) -> int !Reset = { doReset()\n length(listGet(xs, 0) ?: \"\") }\n\
fn readGen(xs) = { doReset()\n length(listGet(xs, 0) ?: \"\") }\n\
fn readRec(xs, k: int) -> int !Reset = match k <= 0 {\n\
    true => { doReset()\n length(listGet(xs, 0) ?: \"\") }\n\
    false => readRec(xs, wrapSub(k, 1))\n\
}\n\
fn pureFormat(s: string) -> string = if s == \"\" { \"\" } else { \"[${s}]\" }\n";

    fn compile_ownership(body: &str) -> crate::error::Result<String> {
        let source = format!("{PRELUDE}{body}");
        let parsed = osprey_syntax::parse_program_for_path("of05_ownership.osp", &source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        with_thread_ownership(|| crate::compile_program(&parsed.program))
    }

    fn assert_refused(case: &str, cell: &str, body: &str) {
        let err = compile_ownership(body).expect_err(&format!(
            "{case}: ownership must refuse mutable cell `{cell}`"
        ));
        let CodegenError::Ownership(found) = err else {
            panic!("{case}: expected Ownership error, got {err:?}");
        };
        assert!(
            found.iter().any(|one| one.value.as_deref() == Some(cell)),
            "{case}: expected refusal naming `{cell}`, got {found:?}"
        );
    }

    #[test]
    fn ownership_refuses_mutable_cell_projections_and_calls_by_name() {
        let cases: [(&str, &str, &str); 13] = [
            (
                "match field",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n match b.items { [_, ...t] => { doReset()\n length(listGet(t, 0) ?: \"\") }\n _ => 0 }\n}\nprint(toString(f()))\n",
            ),
            (
                "match nested field",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n match b.nested.items { [h, ..._] => { doReset()\n length(h) }\n _ => 0 }\n}\nprint(toString(f()))\n",
            ),
            (
                "fused listGet int return",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n match listGet(b.items, 0) { Success { value: s } => { doReset()\n length(s) }\n Failure { error: _ } => 0 }\n}\nprint(toString(f()))\n",
            ),
            (
                "fused mapGet field",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n match mapGet(b.entries, \"k\") { Success { value: s } => { doReset()\n length(s) }\n Failure { error: _ } => 0 }\n}\nprint(toString(f()))\n",
            ),
            (
                "direct call field arg",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n readReset(b.items)\n}\nprint(toString(f()))\n",
            ),
            (
                "pipe and ufcs field arg",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n b.items.readReset()\n}\nprint(toString(f()))\n",
            ),
            (
                "generic and recursive generic field arg",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n wrapAdd(readGen(b.items), readRec(b.items, 1))\n}\nprint(toString(f()))\n",
            ),
            (
                "indirect closure and inline lambda field arg",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n let cb = readReset\n cb(b.items)\n}\nprint(toString(f()))\n",
            ),
            (
                "perform field arg",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n handle Pass { pass xs => { doReset()\n listGet(xs, 0) ?: \"\" } }\n length(perform Pass.pass(b.items))\n}\nprint(toString(f()))\n",
            ),
            (
                "binary and interpolation later effect",
                "b",
                "fn f() -> string = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n b.label + resetStr(\"X\")\n}\nprint(f())\n",
            ),
            (
                "index expression later effect",
                "b",
                "fn f() -> int = {\n mut b = makeOuter(\"A\", 3)\n handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n match b.items[resetZero()] { Success { value: s } => length(s)\n Failure { error: _ } => 0 }\n}\nprint(toString(f()))\n",
            ),
            (
                "self-resetting mut closure cell",
                "cb",
                "fn f() -> string = {\n let cap = \"C\" + toString(1)\n mut cb = fn() => { doReset()\n cap }\n handle Reset { reset => { cb = fn() => \"Z\" } }\n cb()\n}\nprint(f())\n",
            ),
            (
                "file-scope global cell internal handler mutation",
                "g",
                "mut g = makeOuter(\"G\", 3)\nfn stealth(xs: List<string>) -> int = {\n handle Reset { reset => { g = makeOuter(\"N\", 1) } }\n perform Reset.reset()\n length(listGet(xs, 0) ?: \"\")\n}\nprint(toString(stealth(g.items)))\n",
            ),
        ];
        for (case, cell, body) in cases {
            assert_refused(case, cell, body);
        }
    }

    #[test]
    fn ownership_accepts_pure_reads_and_effect_free_callees_on_mutable_cells() {
        let body = "\
fn f() -> string = {\n\
    mut b = makeOuter(\"A\", 3)\n\
    handle Reset { reset => { b = makeOuter(\"B\", 1) } }\n\
    let n = wrapAdd(b.count, listLength(b.items))\n\
    let s = pureFormat(b.label)\n\
    \"${b.label}|${pureFormat(b.label)}|${toString(n)}|${s}\"\n\
}\n\
print(f())\n";
        let compiled = compile_ownership(body);
        assert!(
            compiled.is_ok(),
            "pure reads must compile under ownership: {compiled:?}"
        );
    }
}
