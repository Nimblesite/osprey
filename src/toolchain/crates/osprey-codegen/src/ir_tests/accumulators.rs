//! [BUILTIN-LIST-APPEND] [BUILTIN-LIST-PREPEND] [GC-ARC-PERCEUS]: a loop writes
//! its list accumulator in place exactly when it alone can hold it.

use super::*;

const APPEND: &str = "call i8* @osprey_list_append_take_owned(";
const APPEND_CURSOR: &str = "call i8* @osprey_list_append_take_owned_cursor(";
const PREPEND: &str = "call i8* @osprey_list_prepend_take_owned(";

/// How often the program's own code inserts in place, by side.
fn owned(ir: &str) -> (usize, usize) {
    (
        ir.matches(APPEND).count() + ir.matches(APPEND_CURSOR).count(),
        ir.matches(PREPEND).count(),
    )
}

fn recursive(step: &str) -> String {
    format!(
        "fn kept(xs: List<int>) -> List<int> = xs\n\
         fn build(i: int, out: List<int>) -> List<int> = match i < 9 {{\n\
             true => {step}\n\
             false => out\n}}\nprint(\"${{length(build(0, List()))}}\")\n"
    )
}

fn folded(step: &str) -> String {
    format!(
        "fn kept(xs: List<int>) -> List<int> = xs\n\
         print(\"${{length(fold(range(0, 9), List(), fn(out: List<int>, i: int) => {step}))}}\")\n"
    )
}

#[test]
fn a_loop_that_alone_holds_its_accumulator_inserts_in_place() {
    for (step, appends, prepends) in [
        ("listAppend(out, i)", 1, 0),
        ("listPrepend(out, i)", 0, 1),
        ("listAppend(listAppend(out, i), 7)", 2, 0),
        (
            "listAppend(out, satAdd(length(out), listGet(out, 0) ?: 0))",
            1,
            0,
        ),
        (
            "{\n let next = listAppend(out, i)\n listAppend(next, length(next))\n}",
            2,
            0,
        ),
        (
            "match i > 4 { true => listAppend(out, i) false => out }",
            1,
            0,
        ),
        (
            "if i > 4 { listAppend(out, i) } else { listAppend(out, 1) }",
            2,
            0,
        ),
    ] {
        let ir = module(&folded(step));
        assert_eq!(owned(&ir), (appends, prepends), "fold {step}: {ir}");
        let ir = module(&recursive(&format!("build(satAdd(i, 1), {step})")));
        assert_eq!(owned(&ir), (appends, prepends), "recursion {step}: {ir}");
    }
}

#[test]
fn a_list_something_else_may_hold_keeps_the_checked_insert() {
    for step in [
        "listAppend(kept(out), i)",
        "{\n let other = kept(out)\n listAppend(out, length(other))\n}",
        "{\n let box = [out]\n listAppend(out, length(box))\n}",
        "{\n let size = fn(n: int) => satAdd(n, length(out))\n listAppend(out, size(i))\n}",
        "{\n let out = kept(out)\n listAppend(out, i)\n}",
        "listPrepend(listAppend(out, i), i)",
        "listConcat(out, listAppend(out, i))",
        "match i > 4 { true => listAppend(out, i) false => [i] }",
    ] {
        let ir = module(&folded(step));
        assert_eq!(owned(&ir), (0, 0), "fold {step}: {ir}");
        let ir = module(&recursive(&format!("build(satAdd(i, 1), {step})")));
        assert_eq!(owned(&ir), (0, 0), "recursion {step}: {ir}");
    }
}

#[test]
fn an_older_version_read_again_is_copied() {
    let step = "{\n let first = listAppend(out, i)\n let second = listAppend(out, 7)\n\
                match i > 4 { true => first false => second }\n}";
    let ir = module(&folded(step));
    assert_eq!(owned(&ir), (1, 0), "{ir}");
    assert!(!ir.contains("call i8* @osprey_list_append_take("), "{ir}");
    assert!(ir.contains("call i8* @osprey_list_append_of("), "{ir}");
}

#[test]
fn a_fold_step_may_read_the_list_before_it_extends_it() {
    let step = "{\n let first = listGet(out, 0) ?: 0\n listAppend(out, satAdd(first, i))\n}";
    let ir = module(&folded(step));
    assert_eq!(owned(&ir), (1, 0), "{ir}");
}

#[test]
fn scalar_reads_before_an_insert_need_no_copy() {
    let step = "{\n let first = listGet(out, 0) ?: 0\n build(satAdd(i, 1), listAppend(out, satAdd(first, i)))\n}";
    let branch = "match listGet(out, 0) { Success { value } => listAppend(out, value) Error { message } => listAppend(out, i) }";
    for (source, count) in [(recursive(step), 1), (folded(branch), 2)] {
        let ir = module(&source);
        assert_eq!(owned(&ir), (count, 0), "{ir}");
        assert_eq!(ir.matches("= call i8* (").count(), 0, "{ir}");
    }
}

#[test]
fn each_loop_remembers_its_own_list_and_the_entry_is_declared_once() {
    let ir = module(
        "fn row(n: int) -> List<int> = fold(range(0, n), List(), fn(out: List<int>, i: int) => listAppend(out, i))\n\
         fn rows(n: int) -> List<List<int>> = fold(range(0, n), List(), fn(out: List<List<int>>, i: int) =>\n\
             listAppend(out, fold(range(0, i), List(), fn(cells: List<int>, j: int) => listAppend(cells, j))))\n\
         print(\"${length(row(3))} ${length(rows(3))}\")\n",
    );
    let declared_plain = "declare i8* @osprey_list_append_take_owned(";
    let declared_cursor = "declare i8* @osprey_list_append_take_owned_cursor(";
    assert_eq!(ir.matches(declared_plain).count(), 1, "{ir}");
    assert_eq!(ir.matches(declared_cursor).count(), 1, "{ir}");
    let rows = function_body(&ir, "define internal i8* @rows(i64 %$p0)");
    let slots: std::collections::BTreeSet<&str> = rows
        .lines()
        .filter(|line| line.contains(APPEND) || line.contains(APPEND_CURSOR))
        .filter_map(|line| {
            line.split("i8** ")
                .nth(1)
                .and_then(|rest| rest.split([',', ')']).next())
        })
        .collect();
    assert_eq!(slots.len(), 2, "{rows}");
    for slot in &slots {
        assert!(
            rows.contains(&format!("store i8* null, i8** {slot}")),
            "missing null init for {slot}:\n{rows}"
        );
    }
    let plain = module("let a = listAppend(List(), 1)\nprint(\"${length(a)}\")\n");
    assert!(!plain.contains("_owned"), "{plain}");
}

#[test]
fn a_shadowed_builtin_is_never_trusted() {
    for step in [
        "{\n let length = fn(xs: List<int>) => 1\n listAppend(out, length(out))\n}",
        "{\n let listGet = 3\n listAppend(out, listGet)\n}",
        "listAppend(out, {\n let length = fn(xs: List<int>) => 1\n length(out)\n})",
        "listAppend(out, {\n let f = fn(xs: List<int>) => 1\n match f { length => length(out) }\n})",
    ] {
        let ir = module(&folded(step));
        assert_eq!(owned(&ir), (0, 0), "{step}: {ir}");
        let ir = module(&recursive(&format!("build(satAdd(i, 1), {step})")));
        assert_eq!(owned(&ir), (0, 0), "recursion {step}: {ir}");
    }
}

#[test]
fn both_native_flavors_own_the_same_loops() {
    let ir = ml_module(
        "main () = print \"${length (fold (range (0, 9), [], \\(so, i) => listAppend so i))}\"\n",
    );
    assert_eq!(owned(&ir), (1, 0), "{ir}");
}

#[test]
fn fresh_record_fold_moves_its_list_and_reuses_the_record() {
    for (seed, expected) in [("Held(y = 0.0, out = [])", 1), ("initial", 0)] {
        let ir = ml_module(&format!(
            r"type Held =
    y : float
    out : List<float>

step (h, x) =
    y = h.y + 0.01 * (x - h.y)
    h(y = y, out = listAppend h.out y)

render (input, initial) = length (foldList (input, {seed}, step)).out

main () = print (toString (render ([1.0, 2.0], Held(y = 0.0, out = []))))
"
        ));
        let body = ir
            .split("call i64 @osprey_list_length(")
            .nth(1)
            .expect("fold")
            .split("\n}")
            .next()
            .expect("body");
        assert_eq!(owned(body), (expected, 0), "{body}");
        // [MEM-REUSE-RECORD] Neither fold asks for a record each step: a fresh
        // seed is written where it is, and one the caller passed is kept by
        // `osp_reuse` when the fold is its only owner.
        assert_eq!(
            body.matches("call i8* @osp_alloc_tagged_noinit").count(),
            0,
            "{body}"
        );
        assert_eq!(
            body.matches("call i8* @osp_reuse(").count(),
            1 - expected,
            "{body}"
        );
    }
}

#[test]
fn an_element_borrowed_from_the_old_list_keeps_the_copy() {
    let step = r#"{
        let first = listGet(out, 0) ?: ""
        build(satAdd(i, 1), listAppend(out, first))
    }"#;
    let branch = r#"match listGet(out, 0) {
        Success { value } => listAppend(out, value)
        Error { message } => listAppend(out, "first")
    }"#;
    for (source, count) in [(recursive(step), 1), (folded(branch), 2)] {
        let ir = module(&source.replace("List<int>", "List<string>"));
        assert_eq!(owned(&ir), (0, 0), "{ir}");
        assert_eq!(
            ir.matches("= call i8* @osprey_list_append_of(").count(),
            count,
            "{ir}"
        );
    }
}

#[test]
fn scalar_helpers_borrowing_the_fold_accumulator_do_not_force_a_copy() {
    let helpers = "fn at(xs: List<int>, i: int) -> int = listGet(xs, i) ?: 0\n\
        fn earlier(xs: List<int>, i: int) -> int = match i > 0 {\n\
        true => at(xs, satSub(length(xs), 1)) false => 0 }\n";
    for (read, expected) in [
        ("earlier(out, i)", 1),
        ("satAdd(earlier(out, i), earlier(out, i))", 1),
        ("earlier(kept(out), i)", 0),
    ] {
        let src = folded(&format!("listAppend(out, {read})"));
        assert_eq!(
            owned(&module(&format!("{helpers}{src}"))),
            (expected, 0),
            "{read}"
        );
    }
}

#[test]
fn an_aliased_version_is_never_mutated_in_place() {
    for step in [
        "{\n let snap = out\n let next = listAppend(out, i)\n listAppend(next, length(snap))\n}",
        "{\n let snap = { out }\n let next = listAppend(out, i)\n listAppend(next, length(snap))\n}",
        "{\n let snap = match i > 10 { true => listAppend(out, i) false => out }\n let next = listAppend(snap, i)\n listAppend(next, length(out))\n}",
        "{\n let snap = out\n let next = listPrepend(out, i)\n listPrepend(next, length(snap))\n}",
        "{\n let a = listAppend(out, i)\n let snap = a\n let b = listAppend(a, 7)\n listAppend(b, length(snap))\n}",
    ] {
        let ir = module(&folded(step));
        assert_eq!(owned(&ir), (0, 0), "fold alias {step}: {ir}");
        let ir = module(&recursive(&format!("build(satAdd(i, 1), {step})")));
        assert_eq!(owned(&ir), (0, 0), "recursion alias {step}: {ir}");
    }
    let tco_exit = "type Pair = { a: List<int>, b: List<int> }\n\
        fn leak(i: int, acc: List<int>) -> Pair = {\n\
            let snap = acc\n\
            let next = listAppend(acc, i)\n\
            match i >= 5 { true => Pair { a: snap, b: next } false => leak(satAdd(i, 1), next) }\n\
        }\n\
        let p = leak(0, List())\nprint(\"${length(p.a)},${length(p.b)}\")\n";
    assert_eq!(owned(&module(tco_exit)), (0, 0), "tco exit alias");
}

#[test]
fn length_guard_in_compound_match_scrutinee_still_owns_append() {
    // [BUILTIN-LIST-APPEND] (#619): exact Inflate::coded shape — length(bytes) in
    // a compound || match scrutinee finishes strictly before the recursive arm
    // appends to `bytes`, so ARC must move `bytes` into `append_take_owned`.
    let src = "fn coded(i: int, limit: int, bytes: List<int>) -> List<int> = {\n\
            match i < 0 || length(bytes) > limit {\n\
                true => bytes\n\
                false => match i < 10 {\n\
                    true => coded(satAdd(i, 1), limit, listAppend(bytes, i))\n\
                    false => bytes\n\
                }\n\
            }\n\
        }\n\
        print(\"${length(coded(0, 100, List()))}\")\n";
    let ir = module(src);
    let body = function_body(&ir, "define internal i8* @coded(");
    assert_eq!(owned(&body), (1, 0), "{body}");
    assert!(!body.contains("@osprey_list_append_of("), "{body}");

    // Safety control: a managed List<string> whose match scrutinee reads an
    // element via `listGet` alongside `length` must still keep the copy.
    let managed = "fn coded_str(i: int, limit: int, bytes: List<string>) -> List<string> = {\n\
            match listGet(bytes, 0) {\n\
                Success { value } => match length(bytes) > limit {\n\
                    true => bytes\n\
                    false => coded_str(satAdd(i, 1), limit, listAppend(bytes, value))\n\
                }\n\
                Error { message: _ } => bytes\n\
            }\n\
        }\n\
        print(\"${length(coded_str(0, 10, List()))}\")\n";
    let ir_str = module(managed);
    let body_str = function_body(&ir_str, "define internal i8* @coded_str(");
    assert_eq!(owned(&body_str), (0, 0), "{body_str}");
}

#[test]
fn sliding_window_drop_concat_owns_flat_accumulator_and_rejects_escape() {
    let delay = "fn mixed(line: List<int>, i: int, out: List<int>) -> List<int> = match i < 4 {\n\
            true => mixed(line, satAdd(i, 1), listAppend(out, listGet(line, i) ?: 0))\n\
            false => out\n\
        }\n\
        fn run(b: int, line: List<int>, sum: int) -> int = match b < 10 {\n\
            true => {\n\
                let block = mixed(line, 0, List())\n\
                run(satAdd(b, 1), listConcat(listDrop(line, 4), block), satAdd(sum, length(block)))\n\
            }\n\
            false => sum\n\
        }\n\
        print(\"${run(0, [1, 2, 3, 4, 5, 6, 7, 8], 0)}\")\n";
    let ir = module(delay);
    let body = function_body(&ir, "define internal i64 @run(");
    assert!(
        body.contains("@osprey_list_drop_take_owned("),
        "expected owned drop: {body}"
    );
    assert!(
        body.contains("@osprey_list_concat_take_owned("),
        "expected owned concat: {body}"
    );
    assert!(!body.contains("@osprey_list_drop("), "{body}");
    assert!(!body.contains("@osprey_list_concat("), "{body}");
    // Safety controls: escaping helper, `let` alias, or self-concat must NOT own.
    for bad in [
        "fn sneak(xs: List<int>) -> List<int> = xs\n\
         fn run(b: int, line: List<int>, sum: int) -> int = match b < 4 {\n\
             true => { let s = sneak(line)\n run(satAdd(b, 1), listConcat(listDrop(line, 1), s), sum) }\n\
             false => sum\n\
         }\nprint(\"${run(0, [1, 2, 3], 0)}\")\n",
        "fn run(b: int, line: List<int>, sum: int) -> int = match b < 4 {\n\
             true => { let snap = line\n run(satAdd(b, 1), listConcat(listDrop(line, 1), snap), sum) }\n\
             false => sum\n\
         }\nprint(\"${run(0, [1, 2, 3], 0)}\")\n",
        "fn run(b: int, line: List<int>, sum: int) -> int = match b < 4 {\n\
             true => run(satAdd(b, 1), listConcat(line, line), sum)\n\
             false => sum\n\
         }\nprint(\"${run(0, [1, 2], 0)}\")\n",
    ] {
        let ir = module(bad);
        let body = function_body(&ir, "define internal i64 @run(");
        assert!(!body.contains("@osprey_list_drop_take_owned("), "{body}");
        assert!(!body.contains("@osprey_list_concat_take_owned("), "{body}");
    }
}
