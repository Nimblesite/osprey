use super::*;

#[test]
fn a_generic_functions_returned_lambda_is_inlined_per_call_site() {
    // This program used to be REJECTED: one closure cell has one ABI and
    // the binding may be used at several, so `lambda_value` bailed. The
    // lambda is recorded for inline application instead, so each call site
    // specialises it — and the callee's argument is evaluated ONCE, at the
    // binding, then carried as a value (stmt.rs generic_returned_lambda,
    // closure::Environment).
    let ir = module(
        "fn mk<T>(x: T) = |y| => x\n\
             fn main() -> Unit = {\n\
               let f = mk(1)\n\
               print(\"${f(0)}\")\n\
               print(\"${f(\"a different instantiation\")}\")\n\
             }\n",
    );
    // Both uses answer the captured `1`, so both print the int form; a
    // per-instantiation ABI failure would print one of them as a pointer.
    assert_eq!(
        ir.matches("i64 1").count(),
        2,
        "each call site specialises against the captured value:\n{ir}"
    );
}

#[test]
fn a_still_generic_lambda_with_no_slot_at_all_is_rejected() {
    // The remaining boundary. Inlining needs a call site to specialise
    // against; used as a bare VALUE there is none, and a
    // variables-as-i64 ABI would silently corrupt the string/float
    // instantiations (closure.rs lambda_value).
    let err = compile_err(
        "fn mk<T>(x: T) = |y| => x\n\
             fn main() -> Unit = print(\"${mk(1)}\")\n",
    );
    assert!(matches!(err, CodegenError::Unsupported(_)));
}

#[test]
fn float_literal_match_uses_fcmp() {
    // A float-literal arm drives gen_eq's fcmp-oeq path (pattern.rs 487-491).
    lowers(
        "fn pick(x) = match x {\n\
               1.5 => 1\n\
               _   => 0\n\
             }\n\
             fn main() -> Unit = print(\"${pick(1.5)}\")\n",
        &["fcmp oeq double"],
    );
}

#[test]
fn float_and_bool_elements_box_into_collections() {
    // Boxing a double (bitcast) and a bool (zext) into the uniform i64
    // element ABI — conv.rs box_to_i64's Double + I1 arms.
    lowers(
        "fn main() -> Unit = {\n\
               let fs = listAppend(List(), 1.5)\n\
               let bs = listAppend(List(), true)\n\
               print(\"${listLength(fs)} ${listLength(bs)}\")\n\
             }\n",
        &["bitcast double", "zext i1"],
    );
}

#[test]
fn boolean_equality_zexts_operands_to_i64() {
    // Comparing two bools widens each to i64 for the icmp (conv.rs as_i64's
    // I1 arm).
    lowers(
        "fn main() -> Unit = {\n\
               let a = true\n\
               let b = false\n\
               print(\"${a == b}\")\n\
             }\n",
        &["zext i1", "icmp eq i64"],
    );
}

#[test]
fn float_compared_to_int_promotes_via_sitofp() {
    // A float compared with an int literal promotes the int to double
    // (conv.rs as_double's I64 arm) inside gen_comparison's float branch.
    lowers(
        "fn main() -> Unit = {\n\
               let f = 2.5\n\
               let gt = f > 2\n\
               print(\"${gt}\")\n\
             }\n",
        &["sitofp i64", "fcmp"],
    );
}

#[test]
fn code_point_width_cursor_builtin() {
    // strings.rs codePointWidth dispatch arm (the one cursor builtin not
    // exercised by the broad string sweep).
    lowers(
        "fn main() -> Unit = match codePointWidth(2) {\n\
               Success { value } => print(\"w=${value}\")\n\
               Error { message: message } => print(\"no\")\n\
             }\n",
        &["osp_string_codepoint_width"],
    );
}

#[test]
fn yield_without_value_and_let_bound_lambda_materialize() {
    // `yield` with no operand (fiber.rs gen_yield None) and a let-bound
    // lambda materialized as a closure cell (lower.rs gen_bind lambda arm).
    lowers(
        "fn main() -> Unit = {\n\
               yield\n\
               let inc = fn(x: int) => x + 1\n\
               print(\"${inc(4)}\")\n\
             }\n",
        &["define"],
    );
}

/// #340: a recursive wait on a fiber parameter compiles whether the parameter
/// is unannotated, written `Fiber` with its argument left to inference, or
/// written in full. `Fiber` alone used to pass the check and then fail codegen,
/// because a nullary `Fiber` carried no result type to the recursion.
#[test]
fn a_recursive_wait_compiles_however_its_fiber_parameter_is_written() {
    for annotation in ["", ": Fiber", ": Fiber<int>"] {
        let source = format!(
            "fn work() = 7\n\
             fn waitLoop(fib{annotation}, frame) = match fiberDone(fib) {{\n    1 => await(fib)\n    _ => waitLoop(fib: fib, frame: frame)\n}}\n\
             print(toString(waitLoop(fib: spawn work(), frame: 0)))\n"
        );
        lowers(&source, &["@fiber_await", "@waitLoop"]);
    }
    for annotation in ["", " : (Fiber, int) -> int\nwaitLoop"] {
        let source = format!(
            "work () = 7\n\
             waitLoop{annotation} (fib, frame) = match fiberDone fib\n    1 => await fib\n    _ => waitLoop (fib, frame)\n\
             main () = print (toString (waitLoop (spawn work (), 0)))\n"
        );
        shows(&ml_module(&source), &["@fiber_await"]);
    }
}

#[test]
fn fiber_done_requires_an_argument() {
    // fiberDone with no argument fails loudly (fiber.rs gen_builtin error).
    let err = compile_err("fn main() -> Unit = print(\"${fiberDone()}\")\n");
    assert!(matches!(err, CodegenError::Invalid(_)));
}

#[test]
fn codegen_constructors_are_callable_directly() {
    // builder.rs Codegen::new, the test-only constructor without inferred types.
    let _a = builder::Codegen::new();
}

#[test]
fn codegen_error_display_covers_all_variants() {
    // error.rs Display for every CodegenError variant.
    assert_eq!(
        CodegenError::unsupported("x").to_string(),
        "Osprey cannot compile this code yet: x. Rewrite it in a form the compiler supports, and report it as a compiler gap."
    );
    assert_eq!(
        CodegenError::unknown("n").to_string(),
        "Osprey cannot find `n` while compiling. Check that it is defined, and report it as a compiler bug if it is."
    );
    assert_eq!(
        CodegenError::invalid("p").to_string(),
        "This program cannot be compiled: p. Fix that code, and report it as a compiler bug if the checker accepted it."
    );
}

/// A handler with one RESUMING arm and one SUBSTITUTING arm continues by
/// re-entering its own dispatcher with the same arguments. A plain call
/// there grew one native frame per operation the substituting arm answered:
/// release builds happened to fold it away, debug builds compile at `-O0`
/// where nothing does, and a loop of otherwise constant-space performs
/// exhausted the host stack. The reuse must be a property of the MODULE,
/// not a hope about the optimizer. Implements [EFFECTS-HANDLER-ARMS].
#[test]
fn a_mixed_handler_dispatcher_continues_by_guaranteed_tail_call() {
    let ir = module(
        "effect Log {\n\
               note: fn(int) -> Unit\n\
               control ask: fn(int) -> int\n\
               }\n\
               fn hammer(n) = range(0, n) |> forEach(fn(i) => perform Log.note(i))\n\
               let done = {\n\
                   handle Log {\n\
                       note value => value\n\
                       ask value => resume(1)\n\
                   }\n\
                   hammer(3)\n\
               }\n\
               print(\"done\")\n",
    );
    let body = function_body(
        &ir,
        "define internal i64 @__resume_drive_Log_0(i8* %__env, i8* %__coro)",
    );
    let reentries: Vec<&str> = body
        .lines()
        .filter(|line| line.contains("call i64 @__resume_drive_Log_0"))
        .collect();
    // Both value (`note`) and tail-resumptive control (`ask`) arms re-enter by
    // guaranteed tail call so neither grows host stack or retains roots (#812).
    assert_eq!(reentries.len(), 2, "expected 2 tail re-entries:\n{body}");
    assert!(
        reentries.iter().all(|l| l.contains("musttail call")),
        "{reentries:?}"
    );
    let ask_arm = function_body(&ir, "define internal i64 @__resume_arm_Log_ask_0_1(");
    assert!(
        ask_arm.contains("@__osprey_coro_mark_tail_resume(") && ask_arm.contains("icmp ne i64"),
        "tail resume must guard deferral and unwind arm frame before fallback:\n{ask_arm}"
    );
}

/// A `match` joining an object literal (`__obj_N`) with a row-typed parameter
/// (`__row#…`) names one physical block twice. The join must keep an owner,
/// or field access on the merged value guesses a record by field name: a
/// hard error here, and another record's slots read silently once a second
/// record declares the field (#272).
#[test]
fn match_join_keeps_one_owner_for_one_row_layout() {
    let ir = module(
        "type Region = { region: string, revision: int, json: string }\n\
         fn describe(next) = \"${next.value} ${next.revision}\"\n\
         fn pick(cached, flag) = describe(match flag { true => { revision: 1, value: \"a\" } false => cached })\n\
         fn named(next) = Region { region: \"r\", revision: next.revision, json: next.value }\n\
         fn relabel(cached, flag) = named(match flag { true => { revision: 2, value: \"b\" } false => cached })\n\
         print(pick({ revision: 9, value: \"c\" }, false))\n\
         print(relabel({ revision: 8, value: \"d\" }, true).json)\n",
    );
    // Each body writes slot N once building the literal arm and must read it
    // back through the same row block after the join, never through Region's.
    for header in [
        "define internal i8* @pick(i8* %$p0, i1 %$p1)",
        "define internal i8* @relabel(i8* %$p0, i1 %$p1)",
    ] {
        let body = function_body(&ir, header);
        for slot in ["i32 0, i32 1", "i32 0, i32 2"] {
            let row = body
                .lines()
                .filter(|line| {
                    line.contains("getelementptr { i64, i64, i8* }") && line.ends_with(slot)
                })
                .count();
            assert_eq!(row, 2, "{header} must write and read row {slot}:\n{body}");
        }
    }
}

/// A Result that a match takes apart on the spot is never built: matching a
/// `listGet` branches on the bounds check and reads the element only in bounds.
/// A member scan is a loop of these, so a box per step made every JSON field
/// lookup allocate once per member. Only a failure that binds its
/// `IndexOutOfBounds` record builds it, and only past the bounds branch
/// [BUILTIN-LIST-GET].
#[test]
fn matching_a_list_lookup_allocates_no_result() {
    let ir = module(
        "fn pick(items, index) = match listGet(items, index) {\n\
             Success { value } => value\n\
             Error { message: message } => message.index + message.length\n\
         }\n\
         fn named(items, index) = match listGet(items, index) {\n\
             Success { value } => value\n\
             Error { message: _ } => \"none\"\n\
         }\n\
         print(toString(pick([1, 2, 3], 1)))\n\
         print(named([\"a\"], 4))\n",
    );
    for header in [
        "define internal i64 @pick(i8* %$p0, i64 %$p1, i8** swifterror %__arith_err)",
        "define internal i8* @named(i8* %$p0, i64 %$p1)",
    ] {
        let body = function_body(&ir, header);
        testkit::contents(
            &body,
            &["@osprey_list_try_get"],
            &["@osprey_list_in_bounds", "@osprey_list_get"],
        );
        let lookup = body.find("@osprey_list_try_get").unwrap_or(usize::MAX);
        let built = body.find("@osp_alloc").unwrap_or(usize::MAX);
        assert_eq!(
            built != usize::MAX,
            header.contains("@pick"),
            "only a bound failure builds its record:\n{body}"
        );
        assert!(
            built == usize::MAX || built > lookup,
            "{header} builds the failure before the lookup:\n{body}"
        );
    }
}

#[test]
fn fold_moves_accumulator_after_earlier_borrow_and_keeps_same_stmt_alias_safe() {
    let ir = module(
        "fn countWords(n) = range(0, n) |> fold({ \"a\": 0 }, |m, i| => {\n\
             let seen = (mapGet(m, \"a\") ?: 0) + i\n\
             mapSet(m, \"a\", seen)\n\
         })\n\
         fn conditional(n) = range(0, n) |> fold([], |acc, i| => if i > 0 { listAppend(acc, i) } else { acc })\n\
         fn either(c, a, b) = if c { a } else { b }\n\
         fn keepOld(n) = range(0, n) |> fold([], |acc, i| => either(i > 0, listAppend(acc, i), acc))\n\
         print(toString(length(countWords(3))))\n\
         print(toString(listLength(conditional(3))))\n\
         print(toString(listLength(keepOld(3))))\n",
    );
    let count = function_body(
        &ir,
        "define internal i8* @countWords(i64 %$p0, i8** swifterror %__arith_err)",
    );
    testkit::contents(&count, &["@osprey_map_set_take"], &["@osprey_map_set_of"]);
    let cond = function_body(&ir, "define internal i8* @conditional(i64 %$p0)");
    testkit::contents(
        &cond,
        &["@osprey_list_append_take"],
        &["@osprey_list_append_of"],
    );
    let keep = function_body(&ir, "define internal i8* @keepOld(i64 %$p0)");
    testkit::contents(
        &keep,
        &["@osprey_list_append_of"],
        &["@osprey_list_append_take"],
    );
}

#[test]
fn non_escaping_list_tails_use_stack_views_and_skip_wildcard_heads() {
    let ir = module(
        "fn sumL(xs: List<int>) -> int = match xs { [] => 0  [h, ...t] => h + sumL(t) }\n\
         fn skipOdd(xs: List<int>) -> int = match xs { [] => 0  [_, ...t] => sumL(t) }\n\
         fn tailOf(xs: List<int>) -> List<int> = match xs { [] => []  [_, ...t] => t }\n\
         fn below(p: int, xs: List<int>) -> List<int> = match xs {\n\
             [] => []\n\
             [h, ...t] => if h < p { listPrepend(below(p, t), h) } else { below(p, t) }\n\
         }\n\
         print(toString(skipOdd([1, 2, 3]) + listLength(tailOf([1, 2])) + listLength(below(2, [1, 2, 3]))))\n",
    );
    let sum = function_body(
        &ir,
        "define internal i64 @sumL(i8* %$p0, i8** swifterror %__arith_err)",
    );
    testkit::contents(
        &sum,
        &["@osprey_list_view_into"],
        &["@osprey_list_drop", "@osp_release("],
    );
    let skip = function_body(
        &ir,
        "define internal i64 @skipOdd(i8* %$p0, i8** swifterror %__arith_err)",
    );
    testkit::contents(
        &skip,
        &["@osprey_list_view_into"],
        &["@osprey_list_get", "@osprey_list_drop"],
    );
    let tail = function_body(&ir, "define internal i8* @tailOf(i8* %$p0)");
    testkit::contents(&tail, &["@osprey_list_drop"], &["@osprey_list_view_into"]);
    let below = function_body(&ir, "define internal i8* @below(i64 %$p0, i8* %$p1)");
    testkit::contents(
        &below,
        &["@osprey_list_view_into"],
        &["@osprey_list_drop", "@osp_retain("],
    );
}

#[test]
fn string_byte_literals_specialize_and_rodata_returns_skip_release() {
    let ir = module(
        "fn pickWord(k: int) -> string = match k { 0 => \"the\"  _ => \"other\" }\n\
         fn score(w: string) -> int = (if contains(w, \"o\") { 7 } else { 0 }) + (if startsWith(w, \"t\") { 3 } else { 0 })\n\
         fn run(k: int) -> int = score(pickWord(k))\n\
         print(toString(run(0)))\n",
    );
    let score = function_body(
        &ir,
        "define internal i64 @score(i8* %$p0, i8** swifterror %__arith_err)",
    );
    testkit::contents(
        &score,
        &["@osp_string_index_of_byte", "load i8, i8*"],
        &["@osp_string_index_of(", "@osp_string_starts_with"],
    );
    let run = function_body(
        &ir,
        "define internal i64 @run(i64 %$p0, i8** swifterror %__arith_err)",
    );
    testkit::contents(&run, &["@pickWord"], &["@osp_release(", "@osp_retain("]);
}

#[test]
fn inlined_generic_owned_param_moves_empty_list_under_ownership() {
    let source = "fn addThree(x) = wrapAdd(x, 3)\n\
                  fn restWith(n, step, acc) = match n <= 0 {\n\
                      true => acc\n\
                      false => restWith(wrapSub(n, 1), step, listAppend(acc, step(n)))\n\
                  }\n\
                  fn walkWith(n, step, acc) = match n <= 0 {\n\
                      true => acc\n\
                      false => restWith(wrapSub(n, 1), step, listAppend(acc, step(n)))\n\
                  }\n\
                  fn main() = print(toString(listLength(walkWith(3, addThree, []))))\n";
    let parsed = parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let result = arc::with_thread_ownership(|| compile_program(&parsed.program));
    let ir = result.expect("inlined generic with owned list accumulator must pass ownership");
    testkit::contents(
        &ir,
        &["@osprey_list_append_take"],
        &["@osprey_list_append_of"],
    );
}

#[test]
fn partial_app_shadowed_rodata_and_aliasing_tco_stay_safe() {
    let ir = module(
        "fn readCurried(xs: List<int>) -> fn(int) -> int = fn(n: int) => listLength(xs) + n\n\
         fn captureTail(xs: List<int>) -> fn(int) -> int = match xs {\n\
             [] => fn(n: int) => n\n\
             [_, ...rest] => readCurried(rest)\n\
         }\n\
         fn staticText() -> string = \"hi\"\n\
         fn viaParam(staticText: fn() -> string) -> string = staticText()\n\
         fn useViaParam(n: int) -> int = length(viaParam(fn() => \"dyn:${n}\"))\n\
         fn pairLen(xs: List<int>, acc: int) -> int = match xs {\n\
             [] => acc\n\
             [h, ...rest] => pairLen(rest, acc + h + listLength(xs))\n\
         }\n\
         fn leakViaParamName(xs: List<int>, y: int) -> List<int> = match xs { y => y }\n\
         fn callerLeak(xs: List<int>) -> List<int> = match xs {\n\
             [] => []\n\
             [_, ...rest] => leakViaParamName(rest, 0)\n\
         }\n\
         let f = captureTail([1, 2, 3])\n\
         print(toString(f(4) + useViaParam(7) + pairLen([10, 20, 30], 0) + listLength(callerLeak([1, 2, 3]))))\n",
    );
    let capture = function_body(&ir, "define internal i8* @captureTail(i8* %$p0)");
    testkit::contents(
        &capture,
        &["@osprey_list_drop"],
        &["@osprey_list_view_into"],
    );
    let use_via = function_body(&ir, "define internal i64 @useViaParam(i64 %$p0)");
    // Lowered in place: the text and the number in it are both released [`super::loop_tails`].
    assert_calls(&use_via, "@osp_release(", 2);
    let pair = function_body(
        &ir,
        "define internal i64 @pairLen(i8* %$p0, i64 %$p1, i8** swifterror %__arith_err)",
    );
    testkit::contents(&pair, &["@osprey_list_drop"], &["@osprey_list_view_into"]);
    let caller_leak = function_body(&ir, "define internal i8* @callerLeak(i8* %$p0)");
    testkit::contents(
        &caller_leak,
        &["@osprey_list_drop"],
        &["@osprey_list_view_into"],
    );
    testkit::contents(
        &ir,
        &[
            "declare i64 @osprey_list_length(i8*) readonly nounwind willreturn",
            "declare i64 @osp_strlen(i8*) nounwind willreturn",
        ],
        &["declare i64 @osp_strlen(i8*) readonly"],
    );
}

/// [EFFECTS-GENERIC-RUNTIME]: a generic effect instantiated with a nullary
/// record must share one runtime operation id whether the site carries the
/// nominal name (`x: BoxA`) or the expanded record layout (`m.a`).
#[test]
fn generic_effect_record_alias_handler_matches_perform() {
    let ir = module(
        "type BoxA = { a: int }\n\
         effect Gen<M> { get: fn(M) -> int }\n\
         fn runGet(m) = perform Gen.get(m)\n\
         fn withA(work) = {\n\
             handle Gen { get m => m.a }\n\
             work()\n\
         }\n\
         fn runIt(x: BoxA) = withA(fn() => runGet(x))\n\
         print(\"${runIt(BoxA { a: 42 })}\")\n",
    );
    testkit::contents(
        &ir,
        &[
            "call i8* @__osprey_handler_lookup(i32 0)",
            "call i32 @__osprey_handler_push_scoped(i32 0,",
        ],
        &["@__osprey_handler_push_scoped(i32 1,"],
    );
}
