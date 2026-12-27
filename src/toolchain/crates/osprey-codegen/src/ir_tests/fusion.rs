//! [OPT-FOLD-MAP-FUSION] [OPT-FILTER-LENGTH-FUSION] (#565): list pipelines
//! fused into one allocation-free pass.

use super::*;

const BUILDER_NEW: &str = "call i8* @osprey_list_builder_new";
const BUILDER_PUSH: &str = "call void @osprey_list_builder_push";
const BUILDER_SEAL: &str = "call i8* @osprey_list_builder_seal";

fn fn_body(source: &str, name: &str) -> String {
    function_body(&module(source), &format!("define internal i64 @{name}("))
}

/// [OPT-FILTER-LENGTH-FUSION] `listLength(filterList(xs, pred))` counts
/// directly in one pass without building a filtered list, for lambdas,
/// records, closures, arithmetic predicates, and named function callbacks.
#[test]
fn list_length_of_filter_list_builds_no_list() {
    let note = "type Note = { at: int, key: int }\n";
    for pred in [
        "fn(n) => n.at == slot",
        "fn(n) => satMul(n.key, 2) > slot && n.at != 0",
        "fn(n) => !(n.key < slot)",
        "fn(n) => true",
    ] {
        let src = format!(
            "{note}fn hits(ns: List<Note>, slot: int) = listLength(filterList(ns, {pred}))\n\
             print(hits([Note {{ at: 1, key: 2 }}], 1))\n"
        );
        let body = fn_body(&src, "hits");
        assert_calls(&body, BUILDER_NEW, 0);
        assert_calls(&body, BUILDER_PUSH, 0);
        assert_calls(&body, BUILDER_SEAL, 0);
        assert_calls(&body, "@osprey_list_length(", 1);
        assert_calls(&body, "@osprey_list_read_chunk(", 1);
    }
    let named = "fn isBig(x: int) = x > 5\n\
                 fn hits(xs: List<int>) = listLength(filterList(xs, isBig))\n\
                 print(hits([1, 6, 9]))\n";
    let body = fn_body(named, "hits");
    assert_calls(&body, BUILDER_NEW, 0);
    assert_calls(&body, BUILDER_PUSH, 0);
    assert_calls(&body, "@isBig(", 1);
}

/// Shadowing `filterList` locally, or reusing the filtered list, keeps the
/// non-fused behavior instead of rewriting `listLength(filterList(...))`.
#[test]
fn list_length_of_shadowed_filter_list_is_not_fused() {
    let local = "fn hits(xs: List<int>) = {\n\
                 let filterList = fn(ys: List<int>, n: int) => ys\n\
                 listLength(filterList(xs, 1))\n\
                 }\n\
                 print(hits([1, 2]))\n";
    let body = fn_body(local, "hits");
    assert_calls(&body, BUILDER_NEW, 0);
    assert_calls(&body, "@osprey_list_read_chunk(", 0);
    assert_calls(&body, "@osprey_list_length(", 1);

    let kept = "fn hits(xs: List<int>) = {\n\
                let ys = filterList(xs, fn(x) => x > 1)\n\
                satAdd(listLength(ys), listLength(ys))\n\
                }\n\
                print(hits([1, 2, 3]))\n";
    let kept_body = fn_body(kept, "hits");
    assert_calls(&kept_body, BUILDER_NEW, 1);
}

/// [OPT-FOLD-MAP-FUSION] `foldList(mapList(xs, f), seed, g)` fuses into one
/// pass with zero intermediate list allocation for field projections, total
/// scalar builtins, same-named parameters (`n` -> `n`), outer-name hygiene,
/// chained `mapList(filterList)` / `filterList(mapList)` / `mapList(mapList)`,
/// and record-split accumulators.
#[test]
fn fold_list_of_map_list_builds_no_list() {
    let note = "type Note = { at: int, key: int }\n";
    for body in [
        "foldList(mapList(ns, fn(n) => n.key), 0, fn(s, k) => satAdd(s, k))",
        "foldList(mapList(ns, fn(n) => n.key), 0, fn(s, n) => satAdd(s, n))",
        "foldList(mapList(ns, fn(n) => satMul(n.key, slot)), 0, fn(s, k) => satAdd(s, k))",
        "foldList(mapList(ns, fn(n) => wrapAdd(n.key, n.at)), 0, fn(s, k) => wrapAdd(s, k))",
        "foldList(mapList(filterList(ns, fn(n) => n.at == slot), fn(n) => n.key), 0, fn(s, k) => satAdd(s, k))",
        "foldList(filterList(mapList(ns, fn(n) => n.key), fn(k) => k >= slot), 0, fn(s, k) => satAdd(s, k))",
        "foldList(mapList(mapList(ns, fn(n) => n.key), fn(k) => satMul(k, 2)), 0, fn(s, v) => satAdd(s, v))",
    ] {
        let src = format!(
            "{note}fn total(ns: List<Note>, slot: int) = {body}\n\
             print(total([Note {{ at: 1, key: 2 }}], 1))\n"
        );
        let ir = fn_body(&src, "total");
        assert_calls(&ir, BUILDER_NEW, 0);
        assert_calls(&ir, BUILDER_PUSH, 0);
        assert_calls(&ir, BUILDER_SEAL, 0);
    }

    // Record-split accumulator over fused mapList builds the record only on exit.
    let split_src = "type Note = { at: int, key: int }\n\
                     type Tally = { hits: int, sum: int }\n\
                     fn tally(ns: List<Note>) = foldList(mapList(ns, fn(n) => n.key), Tally { hits: 0, sum: 0 }, fn(t, k) => Tally { hits: satAdd(t.hits, 1), sum: satAdd(t.sum, k) })\n\
                     print(tally([Note { at: 1, key: 7 }]).sum)\n";
    let ir = module(split_src);
    let tally = function_body(&ir, "define internal i8* @tally(");
    let split = function_body(&ir, "define internal i8* @tally$fold0$split$mono0(");
    assert_calls(&tally, BUILDER_NEW, 0);
    assert_calls(&split, BUILDER_NEW, 0);
    assert_calls(&split, BUILDER_PUSH, 0);
}

/// Unsafe or shadowed `mapList` passes stay unfused: arbitrary calls, checked
/// arithmetic that can fail, free accumulator capture, mutable reads, shadowed
/// `mapList`, and reused intermediate lists.
#[test]
fn fold_list_of_unsafe_map_list_keeps_its_list() {
    let helper = "fn bump(x: int) = satAdd(x, 1)\n";
    for body in [
        "foldList(mapList(xs, fn(y) => bump(y)), 0, fn(acc, z) => satAdd(acc, z))",
        "foldList(mapList(xs, fn(y) => y + 1), 0, fn(acc, z) => satAdd(acc, z))",
        "foldList(mapList(xs, fn(y) => satMul(y, acc)), 0, fn(acc, z) => satAdd(acc, z))",
        "{ mut k = 1\n foldList(mapList(xs, fn(y) => satAdd(y, k)), { k = 2\n 0 }, fn(acc, z) => satAdd(acc, z)) }",
        "{ let ys = mapList(xs, fn(y) => satMul(y, 2))\n satAdd(foldList(ys, 0, fn(acc, z) => satAdd(acc, z)), listLength(ys)) }",
    ] {
        let src = format!(
            "{helper}fn total(xs: List<int>, acc: int) = {body}\nprint(total([1, 2, 3], 4))\n"
        );
        let ir = fn_body(&src, "total");
        assert_calls(&ir, BUILDER_NEW, 1);
    }
}

/// LLVM is told that no element is below its range's start, which is how it drops checks that no
/// element can fail. A range built in the function that reads it gives its bounds directly, so LLVM
/// knows them too; one that arrives as an argument has them loaded from its block.
#[test]
fn a_range_element_is_at_least_the_start_of_its_range() {
    let add = "fn add(a: int, b: int) = satAdd(a, b)\n";
    for (range, start) in [
        ("range(3, 9)", "3"),
        ("range(3, 9) |> map(fn(i) => satMul(i, 2))", "3"),
    ] {
        let src = format!("{add}fn total(n: int) = fold({range}, n, add)\nprint(total(1))\n");
        let ir = fn_body(&src, "total");
        shows(&ir, &["icmp slt i64 %", ", 9\n"]);
        assert_eq!(starts(&ir), [start], "{ir}");
    }
    let given =
        format!("{add}fn total(r, n: int) = fold(r, n, add)\nprint(total(range(3, 9), 1))\n");
    let ir = module(&given);
    let loaded = starts(&ir);
    assert!(
        matches!(loaded.as_slice(), [start] if start.starts_with('%')),
        "{loaded:?}"
    );
}

/// What each element in `ir` is held to be at least.
fn starts(ir: &str) -> Vec<&str> {
    ir.lines()
        .filter_map(|line| line.split_once("call i64 @llvm.smax.i64(i64 %"))
        .filter_map(|(_, operands)| operands.split_once(", i64 "))
        .map(|(_, start)| start.trim_end_matches(')'))
        .collect()
}
