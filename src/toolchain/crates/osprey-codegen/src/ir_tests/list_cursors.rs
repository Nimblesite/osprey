//! [BUILTIN-LIST-GET]: a loop reads a list through a cursor on its current chunk.

use super::*;

/// Where `text` resets a read cursor's `slots` pointer to null on loop entry.
fn cursor_resets(text: &str) -> Vec<usize> {
    let read_slots: std::collections::BTreeSet<&str> = text
        .lines()
        .collect::<Vec<_>>()
        .windows(7)
        .filter(|w| {
            w.first().is_some_and(|line| {
                line.contains("getelementptr { i64, i64, i64*, i64 }, ")
                    && line.ends_with("i32 0, i32 2")
            })
        })
        .filter_map(|w| w.get(6).and_then(|line| line.rsplit("i64** ").next()))
        .collect();
    let mut positions: Vec<usize> = read_slots
        .into_iter()
        .flat_map(|slot| {
            let needle = format!("\n  store i64* null, i64** {slot}\n");
            text.match_indices(&needle)
                .map(|(at, _)| at)
                .collect::<Vec<_>>()
        })
        .collect();
    positions.sort_unstable();
    positions
}

/// [BUILTIN-LIST-GET] A loop reads a list through a cursor only when the list is
/// defined before the loop: the cursor borrows the list's storage, so it is emptied
/// on entry to that loop and never used for a list the loop itself makes.
#[test]
fn a_loop_keeps_a_cursor_only_for_a_list_defined_before_it() {
    let loops = "fn total(xs: List<int>, i: int, sum: int) -> int = match i < 9 {\n\
                 true => total(xs, satAdd(i, 1), satAdd(sum, listGet(xs, i) ?: 0))\n\
                 false => sum\n}\n";
    let grows = "fn grow(xs: List<int>, i: int) -> int = match i < 9 {\n\
                 true => grow(listAppend(xs, listGet(xs, i) ?: 0), satAdd(i, 1))\n\
                 false => length(xs)\n}\n";
    let nested = "fn sums(xs: List<int>) -> int = range(0, 3) |> fold(0, fn(a, r) => {\n\
                  let row = listAppend(xs, r)\n\
                  range(0, 3) |> fold(a, fn(b, c) => satAdd(satAdd(b, listGet(row, c) ?: 0), listGet(xs, c) ?: 0))\n})\n";
    let once = "fn one(xs: List<int>) -> int = listGet(xs, 0) ?: 0\n";
    let calls =
        "print(total(listAppend(List(), 1), 0, 0))\nprint(grow(listAppend(List(), 1), 0))\n\
                 print(sums(listAppend(List(), 1)))\nprint(one(listAppend(List(), 1)))\n";
    let ir = module(&[loops, grows, nested, once, calls].concat());
    let body = |name: &str| function_body(&ir, &format!("define internal i64 @{name}("));
    for (name, chunks, allocas, resets, plain) in [
        ("total", 2, 2, 1, 0),
        ("grow", 0, 0, 0, 1),
        ("sums", 2, 2, 2, 0),
        ("one", 0, 0, 0, 1),
    ] {
        let text = body(name);
        assert_calls(&text, "@osprey_list_read_chunk(", chunks);
        assert_calls(&text, "@osprey_list_try_get(", plain);
        assert_calls(&text, "alloca { i64, i64, i64*, i64 }", allocas);
        assert_eq!(cursor_resets(&text).len(), resets, "{text}");
    }
    // `xs` lasts for both loops, so it is emptied once, before the outer one; `row`
    // is new on each turn of the outer loop, so it is emptied inside it.
    let sums = body("sums");
    let resets = cursor_resets(&sums);
    let outer = sums.find("\nL0:").unwrap_or(0);
    let row = sums.find("@osprey_list_append").unwrap_or(0);
    assert!(
        matches!(resets.as_slice(), [first, second] if *first < outer && row < *second),
        "{sums}"
    );
}

/// [BUILTIN-LIST-GET] (#1056) Most lists hold words, so a loop's read falls through to the word:
/// the branch to the byte of a packed list is marked rare, like the one to the next chunk.
#[test]
fn a_loop_reads_a_word_without_a_jump_and_a_packed_byte_out_of_line() {
    for (element, none) in [("int", "0"), ("float", "0.0"), ("bool", "false")] {
        let ir = module(&format!(
            "fn last(xs: List<{element}>, i: int, acc: {element}) -> {element} = match i < length(xs) {{\n\
             true => last(xs, satAdd(i, 1), listGet(xs, i) ?: {none})\n\
             false => acc\n}}\n\
             print(\"${{last(listAppend(List(), {none}), 0, {none})}}\")\n"
        ));
        let (before, after) = ir.split_once("zext i8 ").unwrap_or_default();
        let branch = before.lines().rev().find(|line| line.contains("br i1 "));
        assert!(
            branch.is_some_and(|line| line.ends_with(", !prof !0")) && after.contains("load i64"),
            "{element}: {branch:?}\n{ir}"
        );
    }
}

#[test]
fn loop_reading_invariant_list_through_small_helpers_hoists_cursors() {
    // [BUILTIN-LIST-GET] (#619): exact Png::row -> packed -> at shape.
    let src = "fn at(bytes: List<int>, idx: int) -> int = listGet(bytes, idx) ?: 0\n\
        fn packed(raw: List<int>, idx: int) -> int = satAdd(at(raw, idx), at(raw, satAdd(idx, 1)))\n\
        fn scan(raw: List<int>, n: int) -> int = fold(range(0, n), 0, fn(acc, x) => satAdd(acc, packed(raw, satMul(x, 2))))\n\
        print(\"${scan(listAppend(listAppend(List(), 3), 4), 1)}\")\n";
    let ir = module(src);
    let body = function_body(&ir, "define internal i64 @scan(");
    assert_calls(&body, "@osprey_list_read_chunk(", 2);
    assert_calls(&body, "@osprey_list_try_get(", 0);
}

#[test]
fn append_only_fold_reads_accumulator_via_invalidated_cursor() {
    // [BUILTIN-LIST-GET] [BUILTIN-LIST-APPEND] (#619): exact Inflate::copied &
    // Png::row -> earlier shape — reads of a single-append fold accumulator use
    // a chunk cursor invalidated whenever the header pointer changes (next != prev).
    let src = "fn copied(bytes: List<int>, dist: int, count: int) -> List<int> =\n\
            fold(range(0, count), bytes, fn(so, _) => listAppend(so, listGet(so, satSub(length(so), dist)) ?: 0))\n\
        print(\"${length(copied(listAppend(List(), 7), 1, 5))}\")\n";
    let ir = module(src);
    let body = function_body(&ir, "define internal i8* @copied(");
    assert_calls(&body, "@osprey_list_read_chunk(", 1);
    assert_calls(&body, "@osprey_list_try_get(", 0);
    assert!(
        body.contains("icmp eq i8* "),
        "expected pointer equality check:\n{body}"
    );
    assert!(
        body.contains(", i64 0\n"),
        "expected cursor count invalidation:\n{body}"
    );
}

#[test]
fn loop_scalar_append_uses_inline_write_cursor() {
    // [BUILTIN-LIST-APPEND] (#619): exact pixelcompare::build shape — scalar
    // owned-accumulator append uses an inline write cursor on flat lists and
    // calls osprey_list_append_take_owned_cursor only on capacity growth.
    let src = "fn build(n: int, k: int, i: int, out: List<int>) -> List<int> = match i < n {\n\
            true => build(n, k, satAdd(i, 1), listAppend(out, satMul(i, k)))\n\
            false => out\n}\n\
        print(\"${length(build(10, 7, 0, List()))}\")\n";
    let ir = module(src);
    let body = function_body(&ir, "define internal i8* @build(");
    assert_calls(&body, "@osprey_list_append_take_owned_cursor(", 1);
    assert_calls(&body, "alloca { i8*, i64*, i64, i64 }", 1);
    assert!(
        body.contains("getelementptr i64, i64* "),
        "expected inline flat slot write:\n{body}"
    );
}

#[test]
fn loop_list_get_uses_non_escaping_scalar_cursor_slots() {
    // [BUILTIN-LIST-GET] (#619): exact pixelcompare::differing shape — cursor
    // state lives in non-escaping scalar allocas (mem2reg promotes to CPU
    // registers); the escaping struct scratch is touched only on cold miss.
    let src = "fn differing(a: List<int>, b: List<int>, i: int, n: int, count: int) -> int = match i < n {\n\
            true => {\n\
                let x = listGet(a, i) ?: 0\n\
                let y = listGet(b, i) ?: 0\n\
                differing(a, b, satAdd(i, 1), n, match x == y { true => count false => satAdd(count, 1) })\n\
            }\n\
            false => count\n}\n\
        print(\"${differing(listAppend(List(), 1), listAppend(List(), 2), 0, 1, 0)}\")\n";
    let ir = module(src);
    let body = function_body(&ir, "define internal i64 @differing(");
    assert_calls(&body, "@osprey_list_read_chunk(", 4);
    assert_calls(&body, "alloca i64*", 2);
    // Hot path must not load from the escaping cursor struct before the first read_chunk call.
    let before_miss = body
        .split("@osprey_list_read_chunk(")
        .next()
        .unwrap_or_default();
    assert!(
        !before_miss.contains("getelementptr { i64, i64, i64*, i64 }"),
        "hot path still reads escaping cursor struct:\n{before_miss}"
    );
}

#[test]
fn to_list_map_range_scalar_reserves_flat_cursor() {
    // [BUILTIN-ITER-TOLIST] (#565): scalar toList(map(range(a, b), f)) and
    // toList(range(a, b)) pre-reserve a flat scalar buffer and write inline
    // through a register WriteCursor with zero per-element builder_push calls.
    let scalar = "fn make_floats(n: int) -> List<float> = toList(map(range(0, n), fn(i) => toFloat(i) * 0.5))\n\
        fn make_ints(n: int) -> List<int> = toList(range(0, n))\n\
        print(\"${length(make_floats(160))},${length(make_ints(160))}\")\n";
    let ir = module(scalar);
    for hdr in [
        "define internal i8* @make_floats(",
        "define internal i8* @make_ints(",
    ] {
        let body = function_body(&ir, hdr);
        assert_calls(&body, "@osprey_list_flat_reserve(", 1);
        assert_calls(&body, "@osprey_list_builder_push_of(", 0);
        assert_calls(&body, "@osprey_list_builder_new_of(", 0);
    }
    // Safety controls: managed List<string> and filtered ranges keep the list
    // builder (no speculative flat pre-reserve for sparse filters).
    let managed =
        "fn make_strs(n: int) -> List<string> = toList(map(range(0, n), fn(i) => \"${i}\"))\n\
        fn make_filtered(n: int) -> List<int> = toList(filter(range(0, n), fn(i) => i == 5))\n\
        print(\"${length(make_strs(10))} ${length(make_filtered(1000000))}\")\n";
    let ir_str = module(managed);
    for hdr in [
        "define internal i8* @make_strs(",
        "define internal i8* @make_filtered(",
    ] {
        let body = function_body(&ir_str, hdr);
        assert_calls(&body, "@osprey_list_flat_reserve(", 0);
        assert_calls(&body, "@osprey_list_builder_push_of(", 1);
    }
}

#[test]
fn counted_flat_span_fast_loop_and_controls() {
    // [BUILTIN-LIST-GET] [BUILTIN-LIST-APPEND] (#565): counted +1 self-TCO
    // loops emit a pre-checked branchless fast loop (zero retain on exit,
    // bounded flat write buffer reserved only after read-span checks) alongside
    // the general slow fallback; early-exit and non-+1 loops never reserve.
    let src = "fn copy(xs: List<float>, i: int, out: List<float>) -> List<float> = match i < 160 {\n\
            true => copy(xs, satAdd(i, 1), listAppend(out, (listGet(xs, i) ?: 0.0) * 0.5))\n\
            false => out\n}\n\
        fn earlyAppend(i: int, end: int, out: List<int>) -> List<int> = match i < end {\n\
            true => match i == 4 { true => out false => earlyAppend(satAdd(i, 1), end, listAppend(out, i)) }\n\
            false => out\n}\n\
        fn step2Append(i: int, end: int, out: List<int>) -> List<int> = match i < end {\n\
            true => match i >= 8 { true => out false => step2Append(satAdd(i, 2), end, listAppend(out, i)) }\n\
            false => out\n}\n\
        fn step2(xs: List<int>, i: int, sum: int) -> int = match i < 20 {\n\
            true => step2(xs, satAdd(i, 2), satAdd(sum, listGet(xs, i) ?: 0))\n\
            false => sum\n}\n\
        fn down(xs: List<int>, i: int, sum: int) -> int = match i < 20 {\n\
            true => match i > 0 { true => down(xs, satSub(i, 1), satAdd(sum, listGet(xs, i) ?: 0)) false => sum }\n\
            false => sum\n}\n\
        print(\"${length(copy([1.0], 0, []))} ${length(earlyAppend(0, 1000000000, []))} ${length(step2Append(0, 1000000000, []))} ${step2([1], 0, 0)} ${down([1], 0, 0)}\")\n";
    let ir = module(src);
    let copy = function_body(&ir, "define internal i8* @copy(");
    assert_calls(&copy, "@osprey_list_flat_reserve(", 1);
    assert_calls(&copy, "@osprey_list_read_chunk(", 2);
    assert_calls(&copy, "@osprey_list_append_take_owned_cursor(", 1);
    assert_calls(&copy, "@osp_retain(", 0);
    assert!(
        copy.find("@osprey_list_read_chunk(") < copy.find("@osprey_list_flat_reserve("),
        "flat reserve must run only after read-span probes:\n{copy}"
    );
    assert!(
        copy.contains("icmp sle i64") && copy.contains("4194304"),
        "flat reserve must bound want <= MAX_FLAT_PRE_RESERVE:\n{copy}"
    );
    for hdr in [
        "define internal i8* @earlyAppend(",
        "define internal i8* @step2Append(",
    ] {
        let body = function_body(&ir, hdr);
        assert_calls(&body, "@osprey_list_flat_reserve(", 0);
    }
    for hdr in ["define internal i64 @step2(", "define internal i64 @down("] {
        let body = function_body(&ir, hdr);
        assert_calls(&body, "@osprey_list_read_chunk(", 1);
    }
}

#[test]
fn counted_flat_span_pins_read_roots_only_under_gc() {
    // [OPT-LIST-FLAT-SPAN] (#565): under conservative tracing GC, every fast
    // read list's base `OspreyList*` header is volatile-spilled before probing
    // and cleared on exit so an interior `slots` pointer cannot outlive a
    // swept backing buffer; ARC retains at the caller and emits no spills.
    let src = "fn sumTwo(a: List<int>, b: List<int>, i: int, end: int, acc: int) -> int = match i < end {\n\
            true => match (listGet(a, i) ?: 0) == 999 {\n\
                true => acc\n\
                false => sumTwo(a, b, satAdd(i, 1), end, satAdd(acc, satAdd(listGet(a, i) ?: 0, listGet(b, i) ?: 0)))\n\
            }\n\
            false => acc\n}\n\
        print(\"${sumTwo([1, 2], [3, 4], 0, 2, 0)}\")\n";
    let arc_body = function_body(&module(src), "define internal i64 @sumTwo(");
    assert!(
        !arc_body.contains("store volatile"),
        "ARC mode must not emit GC root spills:\n{arc_body}"
    );
    let gc_ir = arc::with_thread_gc_mode(|| module(src));
    let gc_body = function_body(&gc_ir, "define internal i64 @sumTwo(");
    assert_eq!(
        gc_body.matches("store volatile i8* %$p").count(),
        2,
        "expected one volatile root pin per fast read list:\n{gc_body}"
    );
    assert_eq!(
        gc_body.matches("store volatile i8* null, i8**").count(),
        6,
        "expected volatile root clears on slow entry, early exit, and normal exit:\n{gc_body}"
    );
    let first_pin = gc_body.find("store volatile i8* %$p").unwrap_or(usize::MAX);
    let first_probe = gc_body.find("@osprey_list_read_chunk(").unwrap_or(0);
    assert!(
        first_pin < first_probe,
        "GC root pins must precede read-span probes:\n{gc_body}"
    );
}
