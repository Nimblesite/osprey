//! A loop whose tail stands in a lambda that is called where it is written, or
//! that a small function calls, stays a loop. A list that a loop only hands on
//! moves from round to round.
use super::*;

/// `value |> fn(x) => loop(x)` and `helper(n, fn(x) => loop(x))` become jumps.
#[test]
fn a_tail_in_a_called_lambda_is_a_jump() {
    let ir = module(
        "fn piped(n: int, count: int) -> int = match n {\n\
             0 => count\n\
             _ => wrapSub(n, 1) |> fn(next) => piped(next, wrapAdd(count, 1))\n\
         }\n\
         fn handed(n: int, f: (int) -> int) -> int = match n % 2 {\n\
             0 => f(n)\n\
             _ => f(wrapAdd(n, 1))\n\
         }\n\
         fn hops(n: int, count: int) -> int = match n <= 0 {\n\
             true => count\n\
             false => handed(n, fn(m) => hops(wrapSub(m, 2), wrapAdd(count, 1)))\n\
         }\n\
         fn after(n: int) = |count: int| => curried(wrapSub(n, 1), wrapAdd(count, 1))\n\
         fn curried(n: int, count: int) -> int = match n {\n\
             0 => count\n\
             _ => after(n)(count)\n\
         }\n\
         fn deep(n: int) -> int = match n {\n\
             0 => 0\n\
             _ => wrapSub(n, 1) |> fn(next) => wrapAdd(1, deep(next))\n\
         }\n\
         print(\"${piped(9, 0)} ${hops(9, 0)} ${curried(9, 0)} ${deep(9)}\")\n",
    );
    assert_calls(
        &function_body(&ir, "define internal i64 @piped(i64"),
        "@piped(",
        0,
    );
    let hops = function_body(&ir, "define internal i64 @hops(i64");
    assert_calls(&hops, "@hops(", 0);
    assert_calls(&hops, "@handed(", 0);
    let curried = function_body(&ir, "define internal i64 @curried(i64");
    assert_calls(&curried, "call i64 @", 0);
    assert_calls(
        &function_body(&ir, "define internal i64 @deep(i64"),
        "@deep(",
        1,
    );
}

/// Only a lambda that is written in the call is lowered there. One with a name
/// is called through its closure, and what it answers is released.
#[test]
fn a_named_function_value_is_called() {
    let ir = module(
        "fn staticText() -> string = \"hi\"\n\
         fn viaParam(staticText: fn() -> string) -> string = staticText()\n\
         fn written(n: int) -> int = length(viaParam(fn() => \"dyn:${n}\"))\n\
         fn named(n: int) -> int = {\n\
             let made = fn() => \"dyn:${n}\"\n\
             length(viaParam(made))\n\
         }\n\
         print(\"${wrapAdd(written(7), named(7))}\")\n",
    );
    let written = function_body(&ir, "define internal i64 @written(i64");
    assert_calls(&written, "@viaParam(", 0);
    assert_calls(&written, "@osp_release(", 2);
    let named = function_body(&ir, "define internal i64 @named(i64");
    testkit::contents(&named, &["@viaParam", "@osp_release("], &[]);
}

/// The last round grows a list that the rounds before only handed on. The
/// loop owns it, so the list may be grown in place. One that is read by
/// position stays where the reads' cursor expects it.
#[test]
fn a_list_that_is_only_handed_on_moves() {
    let ir = module(
        "fn growLast(xs: List<int>, n: int) -> List<int> = match n {\n\
             0 => listAppend(xs, 7)\n\
             _ => growLast(xs, wrapSub(n, 1))\n\
         }\n\
         fn growRead(xs: List<int>, n: int) -> List<int> = match n {\n\
             0 => listAppend(xs, 7)\n\
             _ => growRead(xs, wrapSub(n, listGet(xs, 0) ?: 1))\n\
         }\n\
         print(\"${listLength(growLast([1], 3))} ${listLength(growRead([1], 3))}\")\n",
    );
    let moved = function_body(&ir, "define internal i8* @growLast(i8*");
    testkit::contents(&moved, &["@osprey_list_append_take"], &["@growLast("]);
    let read = function_body(&ir, "define internal i8* @growRead(i8*");
    testkit::contents(&read, &["@osprey_list_append_of"], &["@growRead("]);
}
