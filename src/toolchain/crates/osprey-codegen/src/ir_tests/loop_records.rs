//! [OPT-LOOP-RECORD-SPLIT]: a loop over a record of numbers allocates nothing.

use super::*;

const STATE: &str = "type State = { sum: float, last: float, steps: int }\n";
const CALL: &str =
    "let s = step(0, State { sum: 0.0, last: 0.0, steps: 0 })\nprint(\"${s.sum}\")\n";

fn loop_body(source: &str, header: &str) -> String {
    function_body(&module(source), header)
}

/// A constructor on every step: the loop takes one parameter per field, builds
/// the record only where it returns it, and the function as written reads the
/// fields once and calls the loop.
#[test]
fn a_loop_over_a_record_of_numbers_takes_its_fields() {
    let step = "fn step(i, s) = match i < 9 {\n\
                true => step(satAdd(i, 1), State { sum: s.sum + s.last, last: toFloat(i), steps: satAdd(s.steps, 1) })\n\
                false => s\n}\n";
    let ir = module(&[STATE, step, CALL].concat());
    let header = "define internal i8* @step$split(i64 %$p0, double %$p1, double %$p2, i64 %$p3)";
    let body = function_body(&ir, header);
    assert_calls(&body, "call i8* @osp_alloc", 1);
    assert_calls(&body, "@step$split(", 0);
    assert_calls(
        &function_body(&ir, "define internal i8* @step(i64 %$p0, i8* %$p1)"),
        "@step$split(",
        1,
    );
}

/// A record update on a parameter of a declared type splits the same way, and
/// a step that hands the record on unchanged stays inside the loop.
#[test]
fn a_record_update_on_a_declared_parameter_splits() {
    let step = "fn step(i, s: State) = match i < 9 {\n\
                true => match i == 4 {\n\
                true => step(satAdd(i, 1), s)\n\
                false => step(satAdd(i, 1), s { sum: s.sum + 1.0, steps: i })\n}\n\
                false => s\n}\n";
    let body = loop_body(
        &[STATE, step, CALL].concat(),
        "define internal i8* @step$split(i64 %$p0, double %$p1, double %$p2, i64 %$p3)",
    );
    assert_calls(&body, "call i8* @osp_alloc", 1);
    assert_calls(&body, "@step(", 0);
}

/// Left as written: a field that holds a reference, fields out of declaration
/// order, a parameter bound again inside the loop, and an update with no
/// declared type to name its record.
#[test]
fn a_loop_the_rules_do_not_cover_is_left_as_written() {
    let managed = "type Named = { label: string, hits: int }\n\
                   fn step(i, s) = match i < 9 {\n\
                   true => step(satAdd(i, 1), Named { label: s.label, hits: satAdd(s.hits, 1) })\n\
                   false => s\n}\nprint(step(0, Named { label: \"a\", hits: 0 }).label)\n";
    let reordered = "fn step(i, s) = match i < 9 {\n\
                     true => step(satAdd(i, 1), State { last: s.sum, sum: s.last, steps: i })\n\
                     false => s\n}\n";
    let rebound = "fn step(i, s) = match i < 9 {\n\
                   true => {\n let s = State { sum: s.sum + 1.0, last: s.last, steps: i }\n\
                   step(satAdd(i, 1), State { sum: s.sum, last: s.last, steps: s.steps })\n}\n\
                   false => s\n}\n";
    let untyped = "fn step(i, s) = match i < 9 {\n\
                   true => step(satAdd(i, 1), s { steps: i })\n\
                   false => s\n}\n";
    assert!(!module(managed).contains("$split"));
    for step in [reordered, rebound, untyped] {
        assert!(
            !module(&[STATE, step, CALL].concat()).contains("$split"),
            "{step}"
        );
    }
}

/// Two record parameters split one after the other, and a use of the whole
/// record inside the loop builds it from the current field values.
#[test]
fn two_records_split_and_a_stored_record_is_rebuilt() {
    let pair = "type Pair = { left: int, right: int }\n";
    let swap = "fn swap(i, a, b, kept) = match i < 5 {\n\
                true => swap(satAdd(i, 1), Pair { left: b.right, right: a.left }, Pair { left: a.right, right: b.left }, listAppend(kept, a))\n\
                false => listLength(kept)\n}\n\
                print(swap(0, Pair { left: 1, right: 2 }, Pair { left: 3, right: 4 }, List()))\n";
    let ir = module(&[pair, swap].concat());
    let header = "define internal i64 @swap$split$split(i64 %$p0, i64 %$p1, i64 %$p2, i64 %$p3, i64 %$p4, i8* %$p5)";
    let body = function_body(&ir, header);
    assert_calls(&body, "call i8* @osp_alloc", 1);
    assert_calls(&body, "@swap", 0);
}

/// A self-call whose record comes from any other expression still calls the
/// loop, never the function as written: a step that was a jump stays a jump,
/// so a long loop cannot run out of stack.
#[test]
fn every_self_call_in_the_loop_calls_the_loop() {
    let step = "fn other(s: State) = State { sum: s.sum, last: s.last, steps: 0 }\n\
                fn step(i, s) = match i < 9 {\n\
                true => match i == 4 {\n\
                true => step(satAdd(i, 1), other(s))\n\
                false => step(satAdd(i, 1), State { sum: s.sum + 1.0, last: s.last, steps: i })\n}\n\
                false => s\n}\n";
    let body = loop_body(
        &[STATE, step, CALL].concat(),
        "define internal i8* @step$split(i64 %$p0, double %$p1, double %$p2, i64 %$p3)",
    );
    assert_calls(&body, "@step(", 0);
    assert_calls(&body, "@step$split(", 0);
    assert_calls(&body, "call i8* @other(", 1);
}

/// A fold whose step builds the record is written out as a loop over the
/// record's fields: over a list with a closed-over parameter, and over a range.
#[test]
fn a_fold_over_a_record_of_numbers_becomes_a_loop_over_its_fields() {
    let folds = "fn run(xs: List<float>, gain: float) = foldList(xs, State { sum: 0.0, last: 0.0, steps: 0 }, fn(s, x) =>\n\
                 State { sum: s.sum + gain * x, last: x, steps: satAdd(s.steps, 1) })\n\
                 fn count(n) = fold(range(0, n), State { sum: 0.0, last: 0.0, steps: 0 }, fn(s, i) =>\n\
                 State { sum: s.sum + 1.0, last: s.last, steps: i })\n\
                 print(\"${run(listAppend(List(), 1.5), 2.0).sum} ${count(4).steps}\")\n";
    let ir = module(&[STATE, folds].concat());
    let list = "define internal i8* @run$fold0$split(i8* %$p0, i64 %$p1, i64 %$p2, double %$p3, double %$p4, i64 %$p5, double %$p6)";
    let range = "define internal i8* @count$fold0$split(i64 %$p0, i64 %$p1, double %$p2, double %$p3, i64 %$p4)";
    // The record is built only on the way out: at the end, and for a list
    // also where a read past its end leaves the loop (once each in the fast
    // span loop and slow fallback).
    for (header, exits) in [(list, 4), (range, 1)] {
        let body = function_body(&ir, header);
        assert_calls(&body, "call i8* @osp_alloc", exits);
        assert_calls(&body, "$fold0", 0);
    }
}

/// Left as a fold: an accumulator that is no record of numbers, and a source
/// that is no list and no literal range.
#[test]
fn a_fold_the_rules_do_not_cover_stays_a_fold() {
    let sum = "fn total(n) = fold(range(0, n), 0, fn(a, i) => satAdd(a, i))\nprint(total(4))\n";
    let piped = "fn evens(n) = fold(filter(range(0, n), fn(i) => bitAnd(i, 1) == 0), State { sum: 0.0, last: 0.0, steps: 0 }, fn(s, i) =>\n\
                 State { sum: s.sum + 1.0, last: s.last, steps: i })\nprint(evens(9).steps)\n";
    assert!(!module(sum).contains("$fold"));
    assert!(!module(&[STATE, piped].concat()).contains("$fold"));
}

const FILTER_PUSH: &str = "call void @osprey_list_builder_push_borrowed(";

/// The body of `total` in the module `source` compiles to, up to its closing brace.
fn total_body(source: &str) -> String {
    let ir = module(source);
    let (_, rest) = ir
        .split_once("define internal i64 @total(")
        .expect("total is defined");
    rest.split_once("\n}\n").expect("total ends").0.to_owned()
}

/// [OPT-FOLD-FILTER-FUSION] A fold over a filter whose test only reads and
/// compares builds no list in between: field tests, closed-over values, `&&`,
/// `||` and `!`, and a test parameter named differently from the fold's item.
#[test]
fn a_fold_over_a_filter_that_only_answers_builds_no_list() {
    let note = "type Note = { at: int, key: int }\n";
    for test in [
        "fn(n) => n.at == slot",
        "fn(other) => other.key >= slot && other.key < 9 || other.at == 0",
        "fn(n) => !(n.key < slot)",
        "fn(n) => true",
    ] {
        let source = format!(
            "{note}fn total(ns: List<Note>, slot: int) = foldList(filterList(ns, {test}), 0, fn(sum, n) => satAdd(sum, n.key))\n\
             print(total([Note {{ at: 1, key: 2 }}], 1))\n"
        );
        assert_eq!(
            total_body(&source).matches(FILTER_PUSH).count(),
            0,
            "{test}"
        );
    }
}

/// Left as written, because fusing would change what the program does or
/// means: a test that calls, a test whose arithmetic can fail, a test that
/// reads an outer value under the name of the fold's item or accumulator, and
/// a filter kept for another reader.
#[test]
fn a_fold_over_a_filter_the_rules_do_not_cover_keeps_its_list() {
    for body in [
        "foldList(filterList(xs, fn(y) => satMul(y, 2) > x), 0, fn(acc, z) => satAdd(acc, z))",
        "foldList(filterList(xs, fn(y) => y + 1 > x), 0, fn(acc, z) => satAdd(acc, z))",
        "foldList(filterList(xs, fn(y) => y > x), 0, fn(acc, x) => satAdd(acc, x))",
        "foldList(filterList(xs, fn(y) => y > x), 0, fn(x, z) => satAdd(x, z))",
        "{ let kept = filterList(xs, fn(y) => y > x)\n satAdd(foldList(kept, 0, fn(acc, z) => satAdd(acc, z)), listLength(kept)) }",
    ] {
        let source = format!("fn total(xs: List<int>, x: int) = {body}\nprint(total([1, 2, 3], 1))\n");
        assert_calls(&total_body(&source), FILTER_PUSH, 1);
    }
}

/// [OPT-TAIL-SHORT-CIRCUIT] A self-call behind `||` and `&&` in tail position
/// is a tail call: the scan is a loop that reads its list through a cursor.
#[test]
fn a_self_call_behind_or_and_and_is_a_loop() {
    for (body, chunks) in [
        (
            "i >= n || (listGet(xs, i) ?: 0.0) < 9.0 && scan(xs, satAdd(i, 1), n)",
            1,
        ),
        (
            "i < n && ((listGet(xs, i) ?: 0.0) > 9.0 || scan(xs, satAdd(i, 1), n))",
            2,
        ),
        (
            "match i >= n {\n true => true\n false => (listGet(xs, i) ?: 0.0) < 9.0 && scan(xs, satAdd(i, 1), n)\n}",
            1,
        ),
    ] {
        let source = format!("fn scan(xs: List<float>, i: int, n: int) = {body}\nprint(scan([1.0, 2.0], 0, 2))\n");
        let ir = module(&source);
        let (_, rest) = ir.split_once("define internal i1 @scan(").expect("scan is defined");
        let scan = rest.split_once("\n}\n").expect("scan ends").0;
        assert_eq!(scan.matches("call i1 @scan(").count(), 0, "{body}");
        assert_eq!(scan.matches("@osprey_list_read_chunk(").count(), chunks, "{body}");
    }
}

/// Left as written: a self-call on the left of the operator, or one whose
/// answer is used again, is no tail call.
#[test]
fn a_self_call_that_is_not_last_stays_a_call() {
    for body in [
        "i >= n || scan(xs, satAdd(i, 1), n) && (listGet(xs, i) ?: 0.0) < 9.0",
        "i >= n || !scan(xs, satAdd(i, 1), n)",
    ] {
        let source = format!(
            "fn scan(xs: List<float>, i: int, n: int) = {body}\nprint(scan([1.0, 2.0], 0, 2))\n"
        );
        assert!(module(&source).contains("call i1 @scan(i8*"), "{body}");
    }
}

/// [BUILTIN-STRUCTURAL-EQUALS] Record equality stops at the first field that
/// differs: the nested comparison of a later field sits behind the branch on
/// every earlier one, and no field's answer is folded with `and`.
#[test]
fn record_equality_stops_at_the_first_field_that_differs() {
    let source = "type Port = { name: string, channels: int }\n\
                  type Node = { identity: int, ports: List<Port>, label: string }\n\
                  fn same(a: Node, b: Node) = structuralEquals(a, b)\n\
                  print(same(Node { identity: 1, ports: [], label: \"a\" }, Node { identity: 2, ports: [], label: \"a\" }))\n";
    let ir = module(source);
    let (_, rest) = ir
        .split_once("define internal i1 @osp.seq.Node(")
        .expect("Node equality is defined");
    let node = rest.split_once("\n}\n").expect("Node equality ends").0;
    assert_eq!(node.matches("and i1").count(), 0);
    assert_eq!(node.matches("br i1").count(), 3);
    let (first, later) = node
        .split_once("br i1")
        .expect("a branch after the first field");
    assert_eq!(first.matches("call i1 @osp.seq.").count(), 0);
    assert_eq!(later.matches("call i1 @osp.seq.").count(), 1);
}

/// A fold inside a generic function stays where it is: lifted out, it would
/// name a type parameter nothing binds, the rewritten program would fail its
/// check, and every other rewrite in the program would be thrown away with it.
#[test]
fn a_fold_in_a_generic_function_does_not_cost_the_others_their_loop() {
    let source = "type State = { sum: int, count: int }\n\
                  fn tagged<T>(xs: List<int>, tag: T) = {\n\
                  \x20   let s = foldList(xs, State { sum: 0, count: 0 }, fn(acc, x) => {\n\
                  \x20       let keep: T = tag\n\
                  \x20       State { sum: satAdd(acc.sum, x), count: satAdd(acc.count, 1) }\n\
                  \x20   })\n\
                  \x20   s.sum\n\
                  }\n\
                  fn plain(xs: List<int>) = foldList(xs, State { sum: 0, count: 0 }, fn(acc, x) =>\n\
                  \x20   State { sum: satAdd(acc.sum, x), count: satAdd(acc.count, 1) }).sum\n\
                  print(\"${tagged([1, 2], \"a\")} ${plain([3, 4])}\")\n";
    let ir = module(source);
    assert!(ir.contains("@plain$fold0$split"), "plain keeps its loop");
    assert!(
        !ir.contains("@tagged$fold0"),
        "the generic fold is not lifted"
    );
}

/// A file-scope `let` named after a builtin replaces it for the whole program,
/// so no rewrite that relies on that builtin may fire: the fold stays a call
/// of the user's function and the filter keeps its list.
#[test]
fn a_file_scope_let_named_after_a_builtin_stops_every_rewrite_that_uses_it() {
    let lifted = "type State = { sum: int, count: int }\n\
                  let foldList = fn(xs, seed, step) => seed\n\
                  fn run(xs: List<int>) = foldList(xs, State { sum: 0, count: 0 }, fn(s, x) =>\n\
                  \x20   State { sum: satAdd(s.sum, x), count: satAdd(s.count, 1) })\n\
                  print(run([1, 2]).sum)\n";
    assert!(
        !module(lifted).contains("@run$fold0"),
        "the user's foldList is not lifted"
    );
    // The written-out loop counts with satAdd and stops at listLength: a user
    // binding of either keeps the fold as written. Each is checked alone, since
    // one would otherwise hide the other's missing guard (unguarded, these sum
    // [1, 2, 3, 4] to 4 and 1).
    for shadow in [
        "let satAdd = fn(a, b) => wrapAdd(a, satMul(b, 2))",
        "let listLength = fn(xs) => 1",
    ] {
        let source = format!(
            "{shadow}\ntype State = {{ sum: int, count: int }}\nfn run(xs: List<int>) = foldList(xs, State {{ sum: 0, count: 0 }}, fn(s, x) => State {{ sum: wrapAdd(s.sum, x), count: wrapAdd(s.count, 1) }})\nprint(run([1, 2, 3, 4]).sum)\n"
        );
        assert!(!module(&source).contains("@run$fold0"), "{shadow}");
    }
    // The user's satAdd is no pure builtin, so a map body that calls it is
    // not run inside the fold: the mapped list is still built. (A shadowed
    // filterList builds no list at all; its program is the
    // fusion_file_scope_shadow regression.)
    for (shadow, built) in [("let satAdd = fn(a, b) => a", 1), ("let unrelated = 1", 0)] {
        let source = format!(
            "{shadow}\nfn total(xs: List<int>) = foldList(mapList(xs, fn(y) => satAdd(y, 1)), 0, fn(acc, z) => wrapAdd(acc, z))\nprint(total([1, 2, 3]))\n"
        );
        assert_calls(
            &total_body(&source),
            "call i8* @osprey_list_builder_new_of(",
            built,
        );
    }
}
