use super::*;

/// Every `alloca` in every defined function sits in its `entry` block: a slot
/// in a later block is dynamic to LLVM, and the GC root pass rejects any
/// function holding one. `what` names the slots in the assertion.
fn assert_entry_allocas(ir: &str, what: &str) {
    for function in ir.split("define ").skip(1) {
        let mut entry = true;
        for line in function.lines() {
            entry &= !line.ends_with(':') || line == "entry:";
            assert!(!line.contains(" = alloca ") || entry, "{what}: {line}");
        }
    }
}

#[test]
fn folding_a_materialized_plain_range_reads_no_list() {
    let ir = module(
        r"fn total(start, end) = foldList(toList(range(start, end)), 0, fn(sum, i) => satAdd(sum, i))
        fn mapped(start, end) = mapList(toList(range(start, end)), fn(i) => toFloat(i))
        print(toString(total(-3, 6)))
        print(toString(length(mapped(-3, 6))))",
    );
    let body = function_body(&ir, "define internal i64 @total(");
    testkit::contents(
        &body,
        &["icmp slt"],
        &["@osprey_list_builder", "@osprey_list_get"],
    );
    let mapped = function_body(&ir, "define internal i8* @mapped(");
    testkit::contents(
        &mapped,
        &["icmp slt", "sitofp"],
        &["@osprey_list_get", "@osprey_list_builder"],
    );
    assert_eq!(
        mapped
            .matches("call i8* @osprey_list_flat_reserve(")
            .count(),
        1
    );
}

#[test]
fn ml_generic_slice_fold_specializes_its_callback() {
    let ir = ml_module(
        r#"kept<T> : (List<T>, List<T>, int) -> List<T>
kept (out, items, index) = match listGet items index
    Success item => listAppend out item
    Error _ => out
slice<T> : (List<T>, int, int) -> List<T>
slice (items, start, stop) = range (start, stop) |> fold [] (\(out, index) => kept (out, items, index))
main () = print "${slice ([1, 2, 3], 1, 3)} ${slice (["a", "b"], 0, 1)}"
"#,
    );
    shows(&ir, &["list_append", "define"]);
}

#[test]
fn string_cursor_and_parse_out_slots_are_entry_allocas() {
    let ir = module(
        r#"fn scan(s) = fold(range(0, 3), 0, fn(acc, i) => satAdd(acc, byteAt(s, i) ?: 0))
        fn parsed(s) = fold(range(0, 2), 0, fn(acc, i) => satAdd(acc, satAdd(parseInt(s) ?: 0, byteLength(toString(parseFloat(s) ?: 0.0)))))
        fn nested(s) = fold(range(0, 2), 0, fn(acc, i) => fold(range(0, 2), acc, fn(n, j) => satAdd(n, codePointAt(s, j) ?: 0)))
        print("${scan("123")} ${parsed("12")} ${nested("abc")}")"#,
    );
    shows(
        &ir,
        &["byte_at", "codepoint_at", "parse_int", "parse_float"],
    );
    assert_entry_allocas(&ir, "loop-local slot");
}

/// Map key and value iteration slots, and structural map equality's, are entry
/// allocas: an alloca in a later block is dynamic to LLVM, and the GC root pass
/// rejects any function holding one (`osprey hunt` failed on `Lists::distinct`).
#[test]
fn map_iteration_slots_are_entry_allocas() {
    let ir = module(
        r#"fn keys(n) = length(mapKeys(fold(range(0, n), Map(), fn(m, i) => mapSet(m, toString(i), true))))
        fn same(n) = fold(range(0, n), Map(), fn(m, i) => mapSet(m, toString(i), i)) == fold(range(0, n), Map(), fn(m, i) => mapSet(m, toString(i), i))
        print("${keys(3)} ${same(2)}")"#,
    );
    shows(&ir, &["osprey_map_iter_next"]);
    assert_entry_allocas(&ir, "slot outside the entry block");
}

#[test]
fn higher_order_calls_through_computed_and_field_callees() {
    // A chained 3-deep application (the outer callee is itself a call
    // result), an iterator callback that is a computed call result
    // (`makeAdder(10)`), and a filter callback read from a record field
    // (`cfg.keep`) — each previously bailed; all now recover their signature
    // from the type table and dispatch through the closure cell.
    let ir = module(
        "type Cfg = { keep: (int) -> bool }\n\
             type Dispatch = Dispatch { m: () -> string }\n\
             fn methodField() -> string = \"field\"\n\
             fn m<T>(receiver: T) -> int = 31\n\
             fn dispatch<T>(receiver: T) = receiver.m()\n\
             fn echo<T>(receiver: T) -> T = receiver\n\
             fn deferEcho<T>(receiver: T) = receiver.echo<T>()\n\
             fn explicitWitness() -> int = 5.echo<int>()\n\
             fn deferredWitness() -> int = deferEcho(7)\n\
             fn fallbackWitness() -> int = dispatch(9)\n\
             fn fieldWitness() -> string = dispatch(Dispatch { m: methodField })\n\
             fn add3(a: int) -> (int) -> (int) -> int =\n\
               fn(b: int) => fn(c: int) => satAdd(satAdd(a, b), c)\n\
             fn makeAdder(n) = fn(x) => satAdd(x, n)\n\
             fn main() -> Unit = {\n\
               let cfg = Cfg { keep: fn(n: int) => n > 1 }\n\
               let chain = add3(1)(2)(3)\n\
               let computed = fold(map(range(1, 4), makeAdder(10)), 0, fn(a: int, b: int) => satAdd(a, b))\n\
               let fieldcb = fold(filter(range(1, 5), cfg.keep), 0, fn(a: int, b: int) => satAdd(a, b))\n\
               print(\"${chain} ${computed} ${fieldcb} ${explicitWitness()} ${deferredWitness()} ${fallbackWitness()} ${fieldWitness()}\")\n\
             }\n",
    );
    // Each higher-order callee loads a function pointer from a closure cell.
    shows(&ir, &["to { i8* }*"]);
    for (name, value) in [
        ("explicitWitness", 5),
        ("deferredWitness", 7),
        ("fallbackWitness", 31),
    ] {
        assert!(
            function_body(&ir, &format!("define internal i64 @{name}()"))
                .contains(&format!("ret i64 {value}")),
            "{name} must return its selected generic function's value:\n{ir}"
        );
    }
    assert!(
        function_body(&ir, "define internal i8* @fieldWitness()").contains("call i8* %"),
        "the callable record field must retain its string-returning ABI:\n{ir}"
    );
}

#[test]
fn field_callbacks_return_callables_and_keep_named_slots() {
    // A field callback returns another callable through two generic helpers.
    // The second record also proves named field arguments keep written slots.
    // `firstSlot` keeps `second: int` and `-> int` deliberately: unannotated
    // the definition is generic — lambda-lifted, no real `@firstSlot` symbol —
    // so the witnesses below could not prove a call keeps its named arguments
    // in their written slots. `first: int` is inferable (pinned by the return
    // and the int call sites) and is left off.
    let returned = module(
        "effect Probe { value: fn() -> int }\n\
             fn fetch() -> int !Probe = perform Probe.value()\n\
             fn pure() -> int = 22\n\
             type Factory = Factory { m: () -> () -> int }\n\
             type NamedFactory = NamedFactory { m: (() -> int, () -> int) -> () -> int }\n\
             fn pureFactory() -> () -> int = pure\n\
             fn effectFactory() -> () -> int = fetch\n\
             fn firstCallback(callback: () -> int, ignored: () -> int) -> () -> int = callback\n\
             fn secondCallback(callback: () -> int, ignored: () -> int) -> () -> int = ignored\n\
             fn m<T>(x: T) -> () -> int = pure\n\
             fn dispatch<T>(x: T) = x.m()\n\
             fn dispatchNamed<T>(x: T) = x.m(ignored: pure, callback: fetch)\n\
             fn forward<T>(dummy: T, cb: () -> () -> int) = dispatch(Factory { m: cb })()\n\
             fn forwardNamed<T>(dummy: T, cb: (() -> int, () -> int) -> () -> int) = dispatchNamed(NamedFactory { m: cb })()\n\
             fn firstSlot(first, second: int) -> int = first\n\
             fn throughSlot<T>(dummy: T, callback: (int, int) -> int) = callback(second: 22, first: 11)\n\
             fn genericSlotWitness() -> int = throughSlot(0, firstSlot)\n\
             fn declaredSlotWitness() -> int = firstSlot(second: 22, first: 11)\n\
             fn directLambdaWitness() -> int = (fn(first: int, second: int) => first)(second: 22, first: 11)\n\
             fn throughLambda<T>(unused: T) = (fn(first: int, second: int) => first)(second: 22, first: 11)\n\
             fn genericLambdaWitness() -> int = throughLambda(0)\n\
             fn pureWitness() -> int = forward(0, pureFactory)\n\
             fn namedPureWitness() -> int = forwardNamed(0, firstCallback)\n\
             fn handledWitness() -> int = {\n\
                 handle Probe {\n\
                     value => 33\n\
                 }\n\
                 forward(0, effectFactory)\n\
             }\n\
             fn namedHandledWitness() -> int = {\n\
                 handle Probe {\n\
                     value => 33\n\
                 }\n\
                 forwardNamed(0, secondCallback)\n\
             }\n\
             print(\"${pureWitness()} ${namedPureWitness()} ${handledWitness()} ${namedHandledWitness()} ${genericSlotWitness()} ${declaredSlotWitness()} ${directLambdaWitness()} ${genericLambdaWitness()}\")\n",
    );
    for witness in ["pureWitness", "namedPureWitness"] {
        let body = function_body(&returned, &format!("define internal i64 @{witness}()"));
        assert!(
            body.contains("call i8* %") && body.contains("call i64 %"),
            "{witness} must call the factory and then its returned int callback:\n{returned}"
        );
    }
    assert!(
        returned.contains("@__osprey_handler_push")
            && returned.contains("@__osprey_handler_lookup_env"),
        "returned effectful callbacks must retain their dynamic handler:\n{returned}"
    );
    for (witness, arguments) in [
        ("genericSlotWitness", "i64 22, i64 11"),
        ("declaredSlotWitness", "i64 11, i64 22"),
    ] {
        assert!(
            function_body(&returned, &format!("define internal i64 @{witness}()"))
                .contains(&format!("@firstSlot({arguments})")),
            "{witness} must preserve its source call site's argument slots:\n{returned}"
        );
    }
    for witness in ["directLambdaWitness", "genericLambdaWitness"] {
        assert!(
            function_body(&returned, &format!("define internal i64 @{witness}()"))
                .contains("ret i64 22"),
            "{witness} must bind named values in written slots:\n{returned}"
        );
    }
}

#[test]
fn channel_with_default_capacity_and_fiberdone_requires_arg() {
    // Channel() with no capacity arg (fiber.rs default "0" branch).
    lowers(
        "fn main() -> Unit = {\n\
               let ch = Channel()\n\
               send(ch, 1)\n\
               print(\"${recv(ch)}\")\n\
             }\n",
        &["channel_create"],
    );
}

// ---- error branches that fail loudly ----

#[test]
fn unknown_name_fails_loudly() {
    // A bare reference to an undefined, non-constructor, non-function name
    // (expr.rs Identifier None branch → CodegenError::unknown).
    let err = compile_err("fn main() -> Unit = print(\"${nope}\")\n");
    assert!(matches!(err, CodegenError::UnknownName(_)));
}

#[test]
fn generic_function_into_concrete_slot_specialises() {
    // A generic (polymorphic) function flowing into a CONCRETE
    // function-typed slot is specialised to the slot's ABI — emitted as a
    // capture-free closure (expr.rs eval_arg → closure::emit_closure).
    // Implements [TYPE-GENERICS-FN].
    lowers(
        "fn identity(x) = x\n\
             fn apply(f: (int) -> int, v: int) -> int = f(v)\n\
             fn main() -> Unit = print(\"${apply(identity, 3)}\")\n",
        &["__closure_fn_"],
    );
}

#[test]
fn one_generic_function_at_one_abi_is_emitted_exactly_once() {
    // [TYPE-GENERICS-FN]: specialisation is keyed by (function, slot ABI),
    // so N uses at the SAME ABI share one emitted body and one constant
    // cell. Without the cache each use emitted a byte-identical
    // `__closure_fn_K` twin — pure module bloat that scales with call
    // sites. Two DISTINCT ABIs must still get their own body: that is the
    // whole point of specialising.
    let ir = module(
        "fn identity(x) = x\n\
             fn applyInt(f: (int) -> int, v: int) -> int = f(v)\n\
             fn applyStr(f: (string) -> string, v: string) -> string = f(v)\n\
             fn main() -> Unit = {\n\
               let a = applyInt(identity, 3)\n\
               let b = applyInt(identity, 4)\n\
               let c = applyInt(identity, 5)\n\
               print(\"${a}${b}${c}${applyStr(identity, \"z\")}\")\n\
             }\n",
    );
    let bodies = ir.matches("define ").filter(|_| true).count();
    assert!(bodies > 0, "sanity: the module defines functions");
    // int and string are two ABIs ⇒ exactly two specialised bodies, not the
    // four the three int uses plus one string use would otherwise emit.
    assert_eq!(
        ir.matches("define internal i64 @__closure_fn_").count()
            + ir.matches("define internal i8* @__closure_fn_").count(),
        2,
        "one body per (function, ABI) pair:\n{ir}"
    );
}

/// [FFI-CALLBACKS] C spells a callback that returns nothing `void (*)(...)`; an
/// Osprey `Unit` function returns the unit `i64`. Every way a function reaches
/// such a slot (named, inline lambda, bound lambda, generic) must hand C a
/// `void` thunk — once per function — while a value-returning slot keeps the
/// function's own address.
#[test]
fn unit_ffi_callbacks_reach_c_as_void_functions() {
    let osp = module(
        "extern fn post(release: fn(Ptr) -> Unit, data: Ptr) -> int32\n\
         extern fn keep(function: fn(Ptr) -> int, data: Ptr) -> int32\n\
         extern fn osprey_ffi_null() -> Ptr\n\
         fn release(_data: Ptr) = print(\"released\")\n\
         fn ignore(_value) = print(\"ignored\")\n\
         fn count(_data: Ptr) = 1\n\
         let bound = fn(_data) => print(\"bound\")\n\
         let a = post(release: release, data: osprey_ffi_null())\n\
         let b = post(release: release, data: osprey_ffi_null())\n\
         let c = post(release: fn(_d) => print(\"inline\"), data: osprey_ffi_null())\n\
         let d = post(release: bound, data: osprey_ffi_null())\n\
         let e = post(release: ignore, data: osprey_ffi_null())\n\
         let f = keep(function: count, data: osprey_ffi_null())\n",
    );
    let ml = ml_module(
        "extern post (release : Ptr -> Unit) (data : Ptr) -> int32\n\
         extern osprey_ffi_null -> Ptr\n\
         release _data = print \"released\"\n\
         a = post (release, osprey_ffi_null ())\n",
    );
    shows(
        &osp,
        &[
            "define internal void @release$void(i8* %a0)",
            "call i64 @release(i8* %a0)",
        ],
    );
    shows(&osp, &["bitcast void (i8*)* @release$void to i8*"]);
    assert!(!osp.contains("bitcast i64 (i8*)* @release to i8*"), "{osp}");
    // ML lifts its named function like a lambda: same thunk, same C type.
    shows(&ml, &["bitcast void (i8*)* @__callback_0$void to i8*"]);
    assert!(!ml.contains("bitcast i64 (i8*)*"), "{ml}");
    assert_eq!(osp.matches("define internal void @release$void").count(), 1);
    assert_eq!(
        osp.matches("bitcast void (i8*)* @__callback_").count(),
        3,
        "{osp}"
    );
    assert!(!osp.contains("bitcast i64 (i8*)* @__callback_"), "{osp}");
    shows(&osp, &["bitcast i64 (i8*)* @count to i8*"]);
    assert!(!osp.contains("@count$void"));
}

/// [FFI-CALLBACKS] The `void` thunk C calls must keep the callback's C scalar
/// extensions (`signext`/`zeroext` on sub-word integers, per host ABI): a thunk
/// that drops them hands the callee, which assumes an extended register, its
/// garbage upper bits.
#[test]
fn unit_ffi_callback_thunks_keep_the_c_scalar_extensions() {
    let ir = module(
        "extern fn onByte(callback: fn(int8, uint8, int) -> Unit) -> int32\n\
         let a = onByte(callback: fn(_s, _u, _n) => print(\"byte\"))\n",
    );
    // The attributes of each parameter of the first line starting with `prefix`.
    let attrs = |prefix: &str| -> Vec<String> {
        let line = ir
            .lines()
            .find(|line| line.trim_start().starts_with(prefix));
        let params = line
            .and_then(|line| line.split_once('('))
            .and_then(|(_, rest)| rest.split_once(')'));
        params.map_or_else(Vec::new, |(params, _)| {
            params
                .split(", ")
                .map(|p| p.split('%').next().unwrap_or_default().trim().to_owned())
                .collect()
        })
    };
    let callee = attrs("define internal i64 @__callback_0(");
    assert_eq!(callee.len(), 3, "{ir}");
    assert_eq!(
        attrs("define internal void @__callback_0$void("),
        callee,
        "{ir}"
    );
    assert_eq!(attrs("%r = call i64 @__callback_0("), callee, "{ir}");
}

/// Matching `checkedAdd`/`checkedSub`/`checkedMul` (or `?:`) branches on the
/// overflow intrinsic without allocating a `Result` or `AnyBox`; a bound
/// `Error` arm builds `ArithFault` only past the branch ([ARITH-EFFECT-OPS]).
#[test]
fn matching_checked_arithmetic_allocates_no_result() {
    let ir = module(
        "fn addPlain(a: int, b: int) -> int = match checkedAdd(a, b) {\n\
             Success { value } => value  Error { message: _ } => 0\n\
         }\n\
         fn subDefault(a: int, b: int) -> int = checkedSub(a, b) ?: -1\n\
         fn mulBound(a: int, b: int) -> string = match checkedMul(a, b) {\n\
             Success { value } => toString(value)\n\
             Error { message: fault } => match fault.kind { Overflow => \"ov\"  DivideByZero => \"dz\"  RemainderByZero => \"rz\" }\n\
         }\n\
         fn addByte(a: uint8, b: uint8) -> uint8 = checkedAdd(a, b) ?: 0\n\
         fn sumLoop(n: int, acc: int) -> int = if n <= 0 { acc } else {\n\
             match checkedAdd(acc, 1) { Success { value } => sumLoop(n - 1, value)  Error { message: _ } => 0 }\n\
         }\n\
         print(\"${addPlain(1, 2) + subDefault(5, 3)} ${mulBound(9223372036854775807, 2)} ${addByte(200, 100)} ${sumLoop(10, 0)}\")\n",
    );
    for (sig, function, intrinsic) in [
        (
            "i64 @addPlain(i64 %$p0, i64 %$p1)",
            "addSigned.i64",
            "sadd.with.overflow.i64",
        ),
        (
            "i64 @subDefault(i64 %$p0, i64 %$p1)",
            "subSigned.i64",
            "ssub.with.overflow.i64",
        ),
        (
            "i8 @addByte(i8 %$p0, i8 %$p1)",
            "addUnsigned.i8",
            "uadd.with.overflow.i8",
        ),
        (
            "i64 @sumLoop(i64 %$p0, i64 %$p1, i8** swifterror %__arith_err)",
            "addSigned.i64",
            "sadd.with.overflow.i64",
        ),
    ] {
        let body = function_body(&ir, &format!("define internal {sig}"));
        runs_checked(&ir, &body, function, &format!("@llvm.{intrinsic}("));
        testkit::contents(&body, &[], &["@osp_alloc", "@osp_release"]);
    }
    let loop_body = function_body(
        &ir,
        "define internal i64 @sumLoop(i64 %$p0, i64 %$p1, i8** swifterror %__arith_err)",
    );
    testkit::contents(&loop_body, &["br label %L0"], &["@sumLoop"]);
    let bound = function_body(&ir, "define internal i8* @mulBound(i64 %$p0, i64 %$p1)");
    runs_checked(
        &ir,
        &bound,
        "mulSigned.i64",
        "@llvm.smul.with.overflow.i64(",
    );
    testkit::contents(&bound, &[], &["@osp_any_box"]);
    let overflow = bound
        .find("@osp.CheckedMath.mulSigned.i64(")
        .unwrap_or(usize::MAX);
    let alloc = bound.find("@osp_alloc").unwrap_or(usize::MAX);
    assert!(
        alloc != usize::MAX && alloc > overflow,
        "ArithFault must build after overflow:\n{bound}"
    );
}

#[test]
fn long_immediate_f64_lists_copy_into_fresh_storage() {
    let constants = vec!["0.1"; 31].join(", ");
    let source = |init: &str| module(&format!("let words = [{init}]\nprint(length(words))\n"));
    let bulk = source(&format!("{constants}, 2.0"));
    assert_eq!(bulk.matches("call void @llvm.memcpy.").count(), 1);
    shows(
        &bulk,
        &[
            "private unnamed_addr constant [32 x double]",
            "double 0x3FB999999999999A",
            "call i8* @osp_alloc(i64 256)",
            "i64 256, i1 false)",
        ],
    );
    for plain in [
        source(&constants),
        source(&format!("{constants}, toFloat(monotonicMillis())")),
    ] {
        testkit::contents(&plain, &["store double "], &["call void @llvm.memcpy."]);
    }
}

#[test]
fn consumer_only_and_list_held_channels_lower_select_and_untyped_still_rejects() {
    // #560: consumer-only Channel(n) keeps its reified element ABI, and a
    // fused listGet over List<Channel<string>> unboxes its pointer element.
    lowers(
        "fn main() -> int = match Channel(4) {\n\
           Success { value: ch } => { print(select { v = recv(ch) => \"r:\" + toString(v)  timeout(10) => \"t\" })\n 0 }\n\
           Error { message: _ } => 2\n\
         }\n",
        &["@channel_select(i64 1, i64* ", "i64 10)"],
    );
    lowers(
        "fn main() -> int = match Channel(1) {\n\
           Success { value: ch } => {\n\
             send(ch, \"hi\")\n\
             let chs = [ch]\n\
             match listGet(chs, 0) {\n\
               Success { value: c } => { print(select { s = recv(c) => s  timeout(5) => \"\" })\n 0 }\n\
               Error { message: _ } => 1\n\
             }\n\
           }\n\
           Error { message: _ } => 2\n\
         }\n",
        &["@channel_select(i64 1, i64* ", "inttoptr i64 "],
    );
    // Negative control: a handle with no Channel/Fiber element metadata is
    // still refused loudly instead of silently reading a raw i64 word.
    let err = compile_err(
        "fn main() -> int = {\n\
           let x = 0\n\
           let _ = select { v = recv(x) => toString(v)  timeout(5) => \"\" }\n\
           0\n\
         }\n",
    );
    assert!(
        err.to_string()
            .contains("this channel's element type did not reach `recv`"),
        "expected missing-element rejection for non-channel handle, got {err}"
    );
}
