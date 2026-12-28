use super::lowering_1::compile_err_contains;
use super::*;
use crate::testkit::contents;

/// Rendering an erased value goes through its descriptor's render
/// function — never the raw word, which printed heap addresses as
/// integers on every backend while `--check` called the file clean
/// (finding D, [TYPE-ANY]).
#[test]
fn erased_values_render_through_their_descriptor() {
    let ir = module("fn dynamic() -> any = \"a\" + \"b\"\nprint(\"${dynamic()}\")\n");
    shows(&ir, &["call i8* @osp.any.to_string(i8* "]);
    let renderer = function_body(&ir, "define internal i8* @osp.any.to_string(i8* %box)");
    shows(&renderer, &["call i8* %r"]);
}

/// A structural arm over an erased scrutinee narrows by descriptor
/// IDENTITY: the candidate set is computed at compile time from the
/// declared records, each test is one pointer compare, and the bound
/// fields are the deep-boxed children — no field name is compared at run
/// time ([PATTERN-STRUCTURAL], [TYPE-ANY]).
#[test]
fn structural_narrowing_compares_descriptors() {
    let ir = module(
        "type Point = { x: int, y: int }\n\
             fn erased() -> any = Point { x: 1, y: 2 }\n\
             fn describe(v: any) -> int = match v {\n\
               { x, y } => 1\n\
               _ => 0\n\
             }\n\
             print(\"${describe(erased())}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @describe(i8* %$p0)");
    // Narrowing is one descriptor pointer compare per candidate — and no
    // field name may be compared at run time.
    shows(&body, &["icmp eq i8* ", "@osp.any.desc.row.x.y"]);
    contents(
        &body,
        &[],
        &["@strcmp", "@osp_string_equals", "@osp_string_compare"],
    );
    // The erasure deep-boxes through the per-layout boxer, whose slots
    // hold one child box per field.
    shows(&ir, &["call i8* @osp.any.boxrow.Point"]);
}

/// Over a CONCRETE record scrutinee the same structural arm selects
/// statically — field loads, no descriptor anywhere. The tuple pattern is
/// the positional spelling of the same mechanism ([PATTERN-TUPLE]).
#[test]
fn structural_match_on_a_concrete_record_is_static() {
    let ir = module(
        "type Pair = Pair(int, string)\n\
             fn fst(p: Pair) -> int = match p {\n\
               (n, _) => n\n\
             }\n\
             print(\"${fst(Pair(7, \\\"a\\\"))}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @fst(i8* %$p0)");
    // Field loads, no descriptor anywhere.
    contents(&body, &["load i64, i64*"], &["@osp.any.desc"]);
}

#[test]
fn match_lowers_to_phi() {
    lowers(
        "fn pick(a: int, b: int) -> int = match a < b { true => a false => b }\n",
        &["icmp", "br i1", "phi i64"],
    );
}

#[test]
fn mixed_match_transfers_fresh_owners_and_retains_only_borrowed_arms() {
    let ir = module(
        "type Node = Node(int)\nfn choose(flag: bool, old: Node) = match flag { true => old false => Node(7) }\n",
    );
    let body = function_body(&ir, "define internal i8* @choose(i1 %$p0, i8* %$p1)");
    let (arms, joined) = body.split_once(" = phi i8* ").expect("managed match join");
    // `choose` can return `old`, so it owns that parameter
    // [MEM-OWNERSHIP-STATIC-PARAMETERS]: the arm that yields it gives the
    // reference up by clearing its slot, and nothing is counted. The join
    // then transfers it without duplicating a freshly owned arm.
    let (_, after_entry) = arms
        .split_once("store i8* %$p1, i8** %arc.s0")
        .expect("the function owns `old`");
    contents(
        after_entry,
        &["store i8* null, i8** %arc.s0"],
        &["call void @osp_retain("],
    );
    contents(joined, &[], &["call void @osp_retain("]);
    // An arm that yields a FIELD of a parameter yields a borrow: it acquires
    // its own reference before joining.
    let ir = module(
        "type Node = Node(int)\ntype Wrap = { node: Node }\nfn choose(flag: bool, old: Wrap) = match flag { true => old.node false => Node(7) }\n",
    );
    let body = function_body(&ir, "define internal i8* @choose(i1 %$p0, i8* %$p1)");
    let (arms, joined) = body.split_once(" = phi i8* ").expect("managed match join");
    shows(arms, &["call void @osp_retain("]);
    contents(joined, &[], &["call void @osp_retain("]);
}

#[test]
fn repeated_owned_match_operands_are_each_given_up_on_their_own_path() {
    let ir = module(
        "type Node = Node(int)\nfn choose(which: int, old: Node) = match which { 0 => old 1 => old _ => Node(7) }\n",
    );
    let body = function_body(&ir, "define internal i8* @choose(i64 %$p0, i8* %$p1)");
    let (arms, _) = body.split_once(" = phi i8* ").expect("managed match join");
    // `old` is an owned parameter read once on each path. Each arm that yields
    // it gives its reference up on its own path, so every exit carries exactly
    // one reference and none is counted [MEM-OWNERSHIP-STATIC-PATHS].
    let (_, after_entry) = arms
        .split_once("store i8* %$p1, i8** %arc.s0")
        .expect("the function owns `old`");
    let given = after_entry.matches("store i8* null, i8** %arc.s0").count();
    let counted = after_entry
        .matches("call void @osp_retain(i8* %$p1)")
        .count();
    assert_eq!(
        (given, counted),
        (2, 0),
        "each predecessor that yields the parameter must carry one reference:\n{body}"
    );
}

#[test]
fn named_arguments_are_ordered_by_declaration() {
    // Call sites pass b before a; the emitted call must follow declared order.
    // The total helper keeps this fixture focused on argument order.
    let ir = module("fn sub(a, b) = wrapSub(a, b)\nlet r = sub(b: 1, a: 9)\n");
    shows(&ir, &["@sub(i64 9, i64 1)"]);
    let external = module(
        "extern fn takeFirst(first: int, second: int) -> int\n\
             fn namedWitness() -> int = takeFirst(second: 22, first: 11)\n",
    );
    // Extern calls must preserve declaration order and the C ABI.
    shows(
        &function_body(&external, "define internal i64 @namedWitness()"),
        &["@takeFirst(i64 11, i64 22)"],
    );
}

#[test]
fn bound_ffi_callbacks_use_raw_code_pointers() {
    lowers(
        "extern fn print(callback: fn() -> int) -> int\n\
         let callback = fn() => 41\nlet answer = print(callback)\n",
        &["bitcast i64 ()* @__callback_"],
    );
}

#[test]
fn foreign_ffi_callbacks_use_their_raw_code_pointer() {
    lowers(
        "extern fn print(callback: fn() -> int) -> int\nextern fn read() -> int\nlet answer = print(read)\n",
        &["declare i64 @read()", "bitcast i64 ()* @read to i8*"],
    );
}

#[test]
fn bound_capturing_ffi_callbacks_remain_rejected() {
    compile_err_contains(
        "extern fn print(callback: fn() -> int) -> int\nfn invoke(value) = {\nlet callback = fn() => value\nprint(callback)\n}\nlet answer = invoke(41)\n",
        "capturing lambda as an FFI callback",
    );
}

#[test]
fn computed_ffi_closures_are_never_passed_as_code() {
    compile_err_contains(
        "extern fn print(callback: fn() -> int) -> int\nlet callbacks = [fn() => 41]\nlet answer = print(match callbacks {\n[value] => value\n_ => fn() => 0\n})\n",
        "dynamic closure as an FFI callback",
    );
}

#[test]
fn unsupported_construct_fails_loudly() {
    // A construct the backend cannot lower must fail loudly, never
    // silently (CLAUDE.md: no placeholders, fail hard). A method call on a
    // value reaches codegen only through the UFCS rewrite, so a synthetic
    // raw MethodCall node is unsupported.
    let program = osprey_ast::Program {
        statements: vec![osprey_ast::Stmt::Expr {
            value: osprey_ast::Expr::MethodCall {
                target: Box::new(osprey_ast::Expr::Integer(1)),
                method: String::from("frobnicate"),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            },
            doc: None,
            position: None,
        }],
        doc: None,
    };
    let err = compile_program(&program).unwrap_err();
    assert!(matches!(err, CodegenError::Unsupported(_)));
}

// ---- referenced_idents / stmt_idents (lib.rs 62-65) ----

#[test]
fn referenced_idents_walks_lets_funcs_and_nested_modules() {
    let parsed = parse_program(
        "type Ignored = A | B\n\
             module M {\n\
               fn helper(x) = httpGet(url)\n\
               let y = readFile(path)\n\
             }\n\
             let z = spawnProcess(cmd)\n",
    );
    assert!(parsed.errors.is_empty(), "syntax: {:?}", parsed.errors);
    let idents = referenced_idents(&parsed.program);
    // Module body (a Stmt::Module) recurses; its inner fn + let contribute.
    // The `type` declaration hits stmt_idents' catch-all arm.
    assert!(idents.contains("httpGet"));
    assert!(idents.contains("readFile"));
    assert!(idents.contains("spawnProcess"));
}

// ---- iterators: range / map / filter / fold over ranges + lists ----

#[test]
fn range_pipeline_map_filter_foreach_and_fold() {
    // range → map (record stage) → filter (record stage) → forEach (replay
    // both stages, counted loop), plus a fold accumulator. Exercises iter.rs
    // callback_of (named + lambda), replay, for_each, fold, acc_*.
    lowers(
        "fn dbl(x: int) -> int = satMul(x, 2)\n\
             fn big(x: int) -> bool = x > 4\n\
             fn add(a: int, b: int) -> int = satAdd(a, b)\n\
             fn main() -> Unit = {\n\
               range(1, 6) |> map(dbl) |> filter(big) |> forEach(print)\n\
               let s = range(1, 6) |> fold(0, add)\n\
               print(\"sum=${s}\")\n\
             }\n",
        &["@osp_alloc", "icmp ne i64", "alloca i64"],
    );
}

#[test]
fn list_builders_map_filter_fold_and_foreach() {
    // mapList / filterList / foldList / forEachList over a runtime list.
    // Exercises iter.rs list_builder (both branches), fold_list,
    // for_each_list and collections list-builder protocol.
    let ir = module(
        "fn dbl(x: int) -> int = satMul(x, 2)\n\
             fn keep(x: int) -> bool = x > 1\n\
             fn add(a: int, b: int) -> int = satAdd(a, b)\n\
             fn main() -> Unit = {\n\
               let xs = listAppend(listAppend(List(), 1), 2)\n\
               let m = mapList(xs, dbl)\n\
               let f = filterList(xs, keep)\n\
               let t = foldList(xs, 0, add)\n\
               forEachList(xs, print)\n\
               print(\"len=${listLength(m)} f=${listLength(f)} t=${t}\")\n\
             }\n",
    );
    shows(
        &ir,
        &[
            "call i8* @osprey_list_builder_new_of(i32 0)",
            "osprey_list_builder_push",
            "osprey_list_builder_seal",
        ],
    );
    let counts = module(
        "fn main() -> Unit = {\n\
            let xs = listAppend(List(), 2.5)\n\
            print(length(filterList(xs, |x| => x > 0.0)))\n\
            print(isEmpty(filterList(xs, |x| => x < 0.0)))\n\
         }\n",
    );
    assert!(!counts.contains("call i8* @osprey_list_builder_new_of"));
}

#[test]
fn iterator_lambda_callbacks_inline_and_let_bound() {
    // An inline lambda and a let-bound lambda both serve as iterator
    // callbacks — iter.rs callback_of's Lambda arms + the lambdas cache.
    lowers(
        "fn main() -> Unit = {\n\
               let f = fn(x: int) => satAdd(x, 1)\n\
               range(0, 3) |> map(f) |> forEach(fn(x: int) => print(\"v=${x}\"))\n\
             }\n",
        &["call"],
    );
}

#[test]
fn iterator_callback_must_be_fn_or_lambda() {
    // A non-identifier, non-lambda expression in callback position fails
    // loudly (iter.rs callback_of's catch-all Err).
    assert!(matches!(
        compile_err("fn main() -> Unit = forEach(range(0, 3), 1 + 1)\n"),
        CodegenError::Unsupported(_)
    ));
}

// ---- closures / free variables ----

#[test]
fn closure_captures_map_list_object_and_interpolation_free_vars() {
    // A returned closure capturing several outer locals exercises
    // freevars.rs Map/Object/List/interpolation walks and closure.rs
    // capture_list + reload_captures + cell_value (malloc cell).
    lowers(
        "fn make(a: int, b: int) -> () -> int = fn() -> int => {\n\
               let m = { \"k\": a }\n\
               let o = { x: b, y: a }\n\
               let xs = [a, b]\n\
               let shown = \"${a} ${b} ${listLength(xs)}\"\n\
               match a + b { Success { value } => value Error { message: message } => a }\n\
             }\n\
             fn main() -> Unit = {\n\
               let g = make(1, 2)\n\
               print(\"r=${g()}\")\n\
             }\n",
        &["call i8* @osp_alloc", "bitcast i8* %__env"],
    );
}

#[test]
fn nested_closure_returns_closure_value_in_block_tail() {
    // A closure value as a block tail (closure.rs lambda_value path) and a
    // capture-free closure (the constant-global cell branch in cell_value).
    lowers(
        "fn outer() -> () -> int = {\n\
               let k = 9\n\
               fn() => k\n\
             }\n\
             fn pure() -> () -> int = fn() => 7\n\
             fn main() -> Unit = {\n\
               let a = outer()\n\
               let b = pure()\n\
               print(\"${a()} ${b()}\")\n\
             }\n",
        &["private unnamed_addr constant { i8* }"],
    );
}

#[test]
fn named_function_used_as_a_value_emits_forwarder() {
    // A bare top-level function name in value position becomes its closure
    // forwarder cell (closure.rs named_fn_cell + emit_forwarder), then is
    // called through the cell.
    let ir = module(
        "fn dbl(x: int) -> int = satMul(x, 2)\n\
             fn apply(f: (int) -> int, v: int) -> int = f(v)\n\
             fn main() -> Unit = {\n\
               let r = apply(dbl, 21)\n\
               print(\"r=${r}\")\n\
             }\n",
    );
    assert!(ir.contains("@__fnval_") || ir.contains("@__closure"));
}

// ---- pattern matching: union variants, list patterns, result, literals ----

#[test]
fn union_match_binds_variant_fields_and_catch_all() {
    // User-union match: tag load + per-variant branch + field binding
    // (pattern.rs gen_union_match, bind_variant_fields) and a catch-all arm.
    // Each `*` is `int` and may perform `Arith.overflow`, so the program
    // installs a policy ([ARITH-EFFECT-DISCHARGE]).
    let ir = module(
        "type Shape =\n\
               Circle { r: int }\n\
               | Square { s: int }\n\
               | Blank\n\
             fn area(sh: Shape) = match sh {\n\
               Circle { r } => r * r\n\
               Square { s } => s * s\n\
               _ => 0\n\
             }\n\
             fn main() -> Unit = print(\"a=${try area(Circle { r: 3 }) ?: 0}\")\n",
    );
    shows(&ir, &["load i64, i64*", "icmp eq i64"]);
    assert_eq!(
        ir.matches("call { i64, i1 } @osp.CheckedMath.mulSigned.i64(")
            .count(),
        2,
        "both integer multiplication arms must be overflow-checked:\n{ir}"
    );
    runs_checked(&ir, &ir, "mulSigned.i64", "@llvm.smul.with.overflow.i64(");
}

#[test]
fn positional_sub_patterns_bind_by_slot_over_a_named_payload() {
    // `Ctor(a, b)` is the POSITIONAL destructure: column i takes payload
    // slot i, whatever the binder is spelled ([TYPE-UNION-POSITIONAL]).
    // `bind_variant_fields` used to pick its mode from the *declaration* —
    // by slot only when the variant was declared positionally, by name
    // otherwise — while `osprey-types` bound `sub_patterns` by slot for
    // every variant. Over a named payload the two disagreed: a binder that
    // named no field silently bound nothing and the arm body died at
    // `codegen: unknown name a`.
    let ir = module(
        "type Pair = Pair { first: string, second: int }\n\
             fn render(p: Pair) -> string = match p {\n\
               Pair(a, b) => \"${a}|${b}\"\n\
             }\n\
             fn main() -> Unit = print(render(Pair { first: \"ada\", second: 36 }))\n",
    );
    // Slot 0 (`first`, a string) and slot 1 (`second`, an int) are payload
    // fields 1 and 2 — field 0 is the tag. Both must be loaded, at their
    // declared LLVM types, for the two binders to have resolved by column.
    let body = function_body(&ir, "define internal i8* @render");
    shows(&body, &["load i8*, i8**", "load i64, i64*"]);
}

#[test]
fn positional_binders_ignore_field_names_even_when_they_collide() {
    // The dangerous half of the same disagreement. Here every binder IS a
    // declared field name, but in the opposite order, so by-name and
    // by-slot binding disagree *silently* rather than failing: the checker
    // typed `second: string` / `first: int` from the columns while codegen
    // resolved each binder to its like-named slot. The program compiled and
    // printed values of the wrong static types.
    let ir = module(
        "type Pair = Pair { first: string, second: int }\n\
             fn secondSlot(p: Pair) -> int = match p {\n\
               Pair(second, first) => first\n\
             }\n\
             fn main() -> Unit = print(\"n=${secondSlot(Pair { first: \"ada\", second: 36 })}\")\n",
    );
    // `first` sits in column 1, so it must yield slot 1's i64 directly.
    // Binding by name instead reached slot 0 and returned that string
    // pointer `ptrtoint`-cast to i64 out of an `-> int` function, so the
    // program printed a raw heap address that changed between runs.
    let body = function_body(&ir, "define internal i64 @secondSlot");
    contents(&body, &["phi i64"], &["ptrtoint"]);
}

#[test]
fn a_positional_declaration_binds_by_column_through_the_named_form() {
    // The third shape, and the reason the pattern form alone cannot settle
    // every case. A POSITIONALLY declared variant (`Fail(string)`) has only
    // synthetic slot names, which no binder can spell, so the *named* form
    // over it is positional after all and must fall back to the column —
    // `slot_of`'s `declared_positionally` arm. Resolving strictly by name
    // here bound nothing and the arm died at `codegen: unknown name reason`
    // ([TYPE-UNION-POSITIONAL]).
    let ir = module(
        "type Verdict = Pass | Fail(string)\n\
             fn why(v: Verdict) -> string = match v {\n\
               Pass => \"ok\"\n\
               Fail { reason } => reason\n\
             }\n\
             fn main() -> Unit = print(why(Fail(\"bad\")))\n",
    );
    // Slot 0 is payload field 1; loading it as an i8* is the only way the
    // binder could have resolved to a column rather than to a name.
    let body = function_body(&ir, "define internal i8* @why");
    shows(&body, &["load i8*, i8**"]);
}

#[test]
fn single_variant_record_destructures_in_match() {
    // A single-variant type whose sole variant shares the type's name is
    // classified as a record, so it never lands in `union_variants`.
    // Matching it with a constructor pattern must still destructure its
    // fields: the `{ i64 tag, fields… }` block is identical to a union
    // variant's, carrying tag 0. Regression for #175 — this routed to
    // `gen_literal_match`, which rejected the constructor arm
    // ("unsupported construct: destructuring match arm").
    let ir = module(
        "type V = V { a: int, b: int }\n\
             fn first(v) = match v { V { a, b } => a }\n\
             print(\"r=${first(V { a: 10, b: 20 })}\")\n",
    );
    // The field bind loads slot 1 of the block, reached via the tag compare.
    shows(&ir, &["load i64, i64*", "icmp eq i64"]);
}

#[test]
fn list_pattern_match_binds_head_tail_and_fixed_lengths() {
    // List-pattern match: length guards (eq / sge), prefix + rest binding,
    // wildcard element, trailing catch-all (pattern.rs gen_list_match,
    // bind_list_arm).
    let ir = module(
        "type Level = Zero | Param { value: string }\n\
             fn nested(xs) = match xs { [Param { value }, ...rest] => value\n\
               _ => \"none\" }\n\
             fn classify(xs) = match xs {\n\
               []                  => \"empty\"\n\
               [only]              => \"one(${only})\"\n\
               [_, second, ...rest] => \"rest=${listLength(rest)}\"\n\
               other               => \"other(${listLength(other)})\"\n\
             }\n\
             fn main() -> Unit = {\n\
               let xs = listAppend(listAppend(List(), 1), 2)\n\
               print(\"${classify(xs)}:${nested([Param { value: \"u\" }, Zero])}\")\n\
             }\n",
    );
    shows(
        &ir,
        &[
            "osprey_list_length",
            "osprey_list_get",
            "osprey_list_drop",
            "icmp sge i64",
        ],
    );
    let first = module(
        "fn first(xs) = match xs { [head, ...rest] => head\n _ => 0 }\n\
         fn main() -> Unit = print(first([1, 2]))\n",
    );
    assert!(!first.contains("call i8* @osprey_list_drop"));
    let corpus = module(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../osprey/tests/regressions/basics/pattern_matching/pattern_matching_complete.test.osp"
    )));
    shows(&corpus, &["osprey_list_get", "icmp eq i64"]);
}

#[test]
fn result_match_success_and_error_arms() {
    // Result discrimination: branch on the i8 disc, bind Success value /
    // Error message (pattern.rs gen_result_match, emit_result_arm). The
    // Result is a bound value, so it exists; a `listGet` matched directly is
    // fused instead (`matching_a_list_lookup_allocates_no_result`).
    lowers(
        "fn main() -> Unit = {\n\
               let xs = listAppend(List(), 10)\n\
               let found = listGet(xs, 0)\n\
               match found {\n\
                 Success { value } => print(\"v=${value}\")\n\
                 Error { message: message } => print(\"e=${message}\")\n\
               }\n\
             }\n",
        &["icmp eq i8"],
    );
}

/// [MEM-REUSE-WHEN] A function that updates a record owns it, so a record
/// threaded through functions that return a `Result` is given, never counted,
/// all the way down: the caller past its last read moves its reference in, and
/// the update keeps the block. Before in-place reuse the record was lent and
/// every update counted the fields it kept (#868); owning it now saves the
/// block and those counts. A function that stores the record takes it over too.
#[test]
fn a_record_threaded_through_result_functions_is_given_and_kept() {
    let ir = module(
        "type Machine = { names: List<string>, phase: string, steps: int }\n\
         type Moved = { whole: Machine, used: bool }\n\
         fn advance(s: Machine, b: int) = match b < 0 {\n\
             true => Error { message: \"negative\" }\n\
             false => Success { value: Moved { whole: s { steps: b }, used: b > 1 } }\n\
         }\n\
         fn forward(s: Machine, b: int) = finish(b, advance(s, b))\n\
         fn finish(b: int, moved: Result<Moved, string>) = match moved {\n\
             Success { value } => match value.used {\n\
                 true => Success { value: value.whole }\n\
                 false => forward(value.whole, 2)\n\
             }\n\
             Error { message } => Error { message: message }\n\
         }\n\
         fn wrap(s: Machine) = Moved { whole: s, used: true }\n\
         let start = Machine { names: [\"a\"], phase: \"b\", steps: 0 }\n\
         match forward(start, 1) {\n\
             Success { value } => print(value.steps)\n\
             Error { message } => print(message)\n\
         }\n\
         print(wrap(start).used)\n",
    );
    let counts = |name: &str| {
        let body = function_body(&ir, &format!(" @{name}(i8* %$p0"));
        let calls = |callee: &str| body.matches(&format!(" @{callee}(")).count();
        (
            calls("osp_retain"),
            body.matches("store i8* %$p0, i8** %arc.s").count(),
            calls("osp_reuse"),
        )
    };
    assert_eq!(
        counts("forward"),
        (0, 1, 0),
        "the record is taken over and moved on, never counted:\n{ir}"
    );
    // The update keeps the block: no kept field is counted, and no `Machine`
    // block is asked for.
    assert_eq!(
        counts("advance"),
        (0, 1, 1),
        "the update reuses the record it owns:\n{ir}"
    );
    let advance = function_body(&ir, " @advance(i8* %$p0");
    assert!(
        advance.contains("call i8* @osp_reuse(i8* %$p0, "),
        "the parameter itself is what is reused:\n{advance}"
    );
    assert_eq!(
        advance
            .matches("{ i64, i8*, i8*, i64 }* null, i64 1")
            .count(),
        1,
        "the record's size is taken once, for the reuse, and no second block is made:\n{advance}"
    );
    assert_eq!(
        counts("wrap"),
        (0, 1, 0),
        "a stored record is taken over:\n{ir}"
    );
}

/// An inlined lambda whose parameter aliases a caller's last-use local must
/// seal the caller's move state before lowering its body; otherwise an inner
/// statement steals and frees the local before a later read in the same lambda.
#[test]
fn inlined_lambda_does_not_move_caller_last_use_local_before_reread() {
    let ir = module(
        "type Case = { held: string, label: string }\n\
         type Hold = { inner: Case }\n\
         fn make(n: int) -> Case = Case { held: \"h${n}\", label: \"l${n}\" }\n\
         fn wrap(c: Case) -> Hold = Hold { inner: c }\n\
         fn read(c: Case) -> string = c.held + \"/\" + c.label\n\
         fn run_iife(n: int) -> string = {\n\
             let x = make(n)\n\
             (fn(next) => {\n\
                 let first = read(wrap(next).inner)\n\
                 first + \"|\" + read(next)\n\
             })(x)\n\
         }\n\
         fn run_ctor(n: int) -> string = {\n\
             let x = make(n)\n\
             (fn(next) => {\n\
                 let first = read(Hold { inner: next }.inner)\n\
                 first + \"|\" + read(next)\n\
             })(x)\n\
         }\n\
         fn run_pipe(n: int) -> string = {\n\
             let x = make(n)\n\
             x |> (fn(next) => {\n\
                 let first = read(wrap(next).inner)\n\
                 first + \"|\" + read(next)\n\
             })\n\
         }\n\
         fn run_generic_let(n: int) -> string = {\n\
             let x = make(n)\n\
             let y = make(n)\n\
             let f = fn(next, _tag) => {\n\
                 let first = read(wrap(next).inner)\n\
                 first + \"|\" + read(next)\n\
             }\n\
             let a = f(x, 1)\n\
             a + f(y, \"s\")\n\
         }\n\
         print(run_iife(1) + run_ctor(2) + run_pipe(3) + run_generic_let(4))\n",
    );
    for (name, stop) in [
        ("run_iife", "call i8* @wrap("),
        ("run_ctor", "call i8* @read("),
        ("run_pipe", "call i8* @wrap("),
        ("run_generic_let", "call i8* @wrap("),
    ] {
        let body = function_body(&ir, &format!("define internal i8* @{name}(i64 %$p0)"));
        let (before_first, _) = body
            .split_once(stop)
            .unwrap_or_else(|| panic!("missing `{stop}` in {name}:\n{body}"));
        assert!(
            before_first.contains("call void @osp_retain("),
            "{name} moved caller's last-use local before rereading it inside an inlined lambda:\n{body}"
        );
    }
}

/// Holdout: nested inlined lambdas inside match arms and list builders must
/// also keep a caller's last-use local alive before rereading it.
#[test]
fn nested_inlined_lambdas_in_match_and_list_preserve_caller_local() {
    let ir = module(
        "type Case = { held: string, label: string }\n\
         type Hold = { inner: Case }\n\
         fn make(n: int) -> Case = Case { held: \"h${n}\", label: \"l${n}\" }\n\
         fn wrap(c: Case) -> Hold = Hold { inner: c }\n\
         fn read(c: Case) -> string = c.held + \"/\" + c.label\n\
         fn run_nested(n: int, take_arm: bool) -> string = {\n\
             let x = make(n)\n\
             match take_arm {\n\
                 true => (fn(a) => (fn(b) => {\n\
                     let xs = [wrap(b).inner, b]\n\
                     read(listGet(xs, 0) ?: a) + \"|\" + read(a) + \"|\" + read(b)\n\
                 })(a))(x)\n\
                 false => read(x)\n\
             }\n\
         }\n\
         print(run_nested(1, true) + run_nested(2, false))\n",
    );
    let body = function_body(&ir, "define internal i8* @run_nested(i64 %$p0, i1 %$p1)");
    let (before_wrap, _) = body
        .split_once("call i8* @wrap(")
        .unwrap_or_else(|| panic!("missing `call i8* @wrap(` in run_nested:\n{body}"));
    assert!(
        before_wrap.contains("call void @osp_retain("),
        "run_nested moved caller local before nested inlined lambda reread:\n{body}"
    );
}
