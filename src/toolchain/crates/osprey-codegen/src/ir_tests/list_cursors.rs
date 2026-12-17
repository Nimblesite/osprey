//! [BUILTIN-LIST-GET]: a loop reads a list through a cursor on its current chunk.

use super::*;

/// Where `text` stores 0 to `field` of a cursor. Only a cursor's own field
/// counts: other records store a first 0 too.
fn zeroed(text: &str, field: u8) -> Vec<usize> {
    let opens = |line: &str| {
        line.contains("getelementptr { i64, i64, i64* }, ")
            && line.ends_with(&format!("i32 0, i32 {field}"))
    };
    text.match_indices("\n  store i64 0, ")
        .map(|(at, _)| at)
        .filter(|at| {
            let before = text.get(..*at).unwrap_or_default();
            before.lines().next_back().is_some_and(opens)
        })
        .collect()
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
    for (name, cursors, plain) in [
        ("total", 1, 0),
        ("grow", 0, 1),
        ("sums", 2, 0),
        ("one", 0, 1),
    ] {
        let text = body(name);
        assert_calls(&text, "@osprey_list_read_chunk(", cursors);
        assert_calls(&text, "@osprey_list_try_get(", plain);
        assert_calls(&text, "alloca { i64, i64, i64* }", cursors);
        assert_eq!(zeroed(&text, 1).len(), cursors, "{text}");
        assert_eq!(
            zeroed(&text, 0).len(),
            cursors,
            "the first index is read unset: {text}"
        );
    }
    // `xs` lasts for both loops, so it is emptied once, before the outer one; `row`
    // is new on each turn of the outer loop, so it is emptied inside it.
    let sums = body("sums");
    let resets = zeroed(&sums, 1);
    let outer = sums.find("\nL0:").unwrap_or(0);
    let row = sums.find("@osprey_list_append").unwrap_or(0);
    assert!(
        matches!(resets.as_slice(), [first, second] if *first < outer && row < *second),
        "{sums}"
    );
}
