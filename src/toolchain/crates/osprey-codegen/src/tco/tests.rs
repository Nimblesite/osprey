//! Regression tests for checked-add accumulator TCO (`tco.rs`), including OF-04 (#541).

fn compile(source: &str) -> String {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    crate::compile_program(&parsed.program).expect("codegen")
}

fn compile_arith_trace(source: &str) -> String {
    let parsed = osprey_syntax::parse_program(source);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    crate::compile_program_arith_trace(&parsed.program, "test.osp".to_owned()).expect("codegen")
}

fn function_body<'a>(ir: &'a str, header: &str) -> &'a str {
    ir.split_once(header)
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .map(|(body, _)| body)
        .expect("function present and closes")
}

#[test]
fn checked_add_recursion_lowers_to_loop_with_overflow_check() {
    let ir = compile(
        "fn add(a, b) = a + b\n\
         fn steps(n) = match n {\n\
             1 => 0\n\
             _ => add(1, steps(n - 1))\n\
         }\n\
         fn main() = print(\"${steps(10)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @steps(");
    assert!(
        !body.contains("call i64 @steps("),
        "expected loop without recursive self-call:\n{body}"
    );
    assert!(
        body.contains("@llvm.sadd.with.overflow.i64"),
        "expected checked overflow add in accumulator loop:\n{body}"
    );
}

#[test]
fn negative_summand_does_not_trigger_checked_add_tco() {
    let ir = compile(
        "fn down(n) = match n {\n\
             0 => 0\n\
             _ => -1 + down(n - 1)\n\
         }\n\
         fn main() = print(\"${down(5)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @down(");
    assert!(
        body.contains("call i64 @down("),
        "negative summand must stay recursive to preserve overflow semantics:\n{body}"
    );
}

#[test]
fn guarded_nonneg_mod_div_lowers_to_checked_add_loop() {
    let ir = compile(
        "fn add(a, b) = a + b\n\
         fn modp(a, b) = a % b\n\
         fn div10(n) = intDiv(n, 10)\n\
         fn digsum(n) = match (n < 10) {\n\
             true  => n\n\
             false => add(modp(n, 10), digsum(div10(n)))\n\
         }\n\
         fn main() = print(\"${digsum(12345)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @digsum(");
    assert!(
        !body.contains("call i64 @digsum("),
        "expected guarded mod/div recursion to lower to loop:\n{body}"
    );
    assert!(
        body.contains("@llvm.sadd.with.overflow.i64"),
        "expected checked overflow add in digsum loop:\n{body}"
    );
}

#[test]
fn collatz_style_pure_helpers_lower_to_checked_add_loop() {
    let ir = compile(
        "fn half(n) = intDiv(n, 2)\n\
         fn next3(n) = add(mul(3, n), 1)\n\
         fn collatz(n) = match n {\n\
             1 => 0\n\
             _ => match modp(n, 2) {\n\
                 0 => add(1, collatz(half(n)))\n\
                 _ => add(1, collatz(next3(n)))\n\
             }\n\
         }\n\
         fn add(a, b) = a + b\n\
         fn mul(a, b) = a * b\n\
         fn modp(a, b) = a % b\n\
         fn main() = print(\"${collatz(27)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @collatz(");
    assert!(
        !body.contains("call i64 @collatz("),
        "expected collatz pure helpers to lower to loop:\n{body}"
    );
    assert!(
        body.contains("@llvm.sadd.with.overflow.i64"),
        "expected checked overflow add in collatz loop:\n{body}"
    );
}

#[test]
fn unguarded_base_or_negative_step_stays_recursive() {
    let ir = compile(
        "fn badStep(n) = match (n < 10) {\n\
             true  => n\n\
             false => 1 + badStep(n - 20)\n\
         }\n\
         fn badBase(n, m) = match (n < 10) {\n\
             true  => m\n\
             false => 1 + badBase(intDiv(n, 10), m)\n\
         }\n\
         fn main() = print(\"${badStep(15) + badBase(15, -5)}\")\n",
    );
    let step_ir = function_body(&ir, "define internal i64 @badStep(");
    assert!(
        step_ir.contains("call i64 @badStep("),
        "negative step stays recursive"
    );
    let base_ir = function_body(&ir, "define internal i64 @badBase(");
    assert!(
        base_ir.contains("call i64 @badBase("),
        "unguarded base stays recursive"
    );
}

/// OF-04 Repro 4A: sized-integer match scrutinee must never emit `icmp eq i64` on `i32`.
#[test]
fn sized_int_scrutinee_never_emits_mismatched_i64_icmp() {
    let ir = compile(
        "fn steps32(n: int) -> int = match toInt32(n) {\n\
             0 => 0\n\
             _ => 1 + steps32(n - 1)\n\
         }\n\
         fn main() = print(\"${steps32(5)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @steps32(");
    assert!(
        !body.contains("icmp eq i64") || body.contains("icmp eq i32"),
        "sized-int scrutinee must compare as i32, never i64:\n{body}"
    );
    assert!(
        body.contains("icmp eq i32"),
        "expected i32 comparison for toInt32(n):\n{body}"
    );
}

/// OF-04 Repro 4B: non-constant divisor/mod (direct or via helper) can raise
/// DivideByZero/RemainderByZero before outer additions run, so eager
/// checked-add TCO must not overtake it.
#[test]
fn dynamic_div_or_rem_in_step_stays_recursive() {
    let ir = compile(
        "fn helperDiv(x: int) -> int = intDiv(1, x)\n\
         fn divStep(n: int) -> int = match n == 0 {\n\
             true  => 0\n\
             false => 5000000000000000000 + divStep(n - 1 + (0 * intDiv(1, n - 1)))\n\
         }\n\
         fn helperDivStep(n: int) -> int = match n == 0 {\n\
             true  => 0\n\
             false => 5000000000000000000 + helperDivStep(n - 1 + (0 * helperDiv(n - 1)))\n\
         }\n\
         fn remStep(n: int) -> int = match n == 0 {\n\
             true  => 0\n\
             false => 5000000000000000000 + remStep(n - 1 + (0 * (1 % (n - 1))))\n\
         }\n\
         fn main() = print(\"${divStep(3) + helperDivStep(3) + remStep(3)}\")\n",
    );
    let div_ir = function_body(&ir, "define internal i64 @divStep(");
    assert!(
        div_ir.contains("call i64 @divStep("),
        "dynamic intDiv step must stay recursive to preserve DivideByZero order:\n{div_ir}"
    );
    let hdiv_ir = function_body(&ir, "define internal i64 @helperDivStep(");
    assert!(
        hdiv_ir.contains("call i64 @helperDivStep("),
        "helper dynamic intDiv step must stay recursive:\n{hdiv_ir}"
    );
    let rem_ir = function_body(&ir, "define internal i64 @remStep(");
    assert!(
        rem_ir.contains("call i64 @remStep("),
        "dynamic remainder step must stay recursive to preserve RemainderByZero order:\n{rem_ir}"
    );
}

/// OF-04 Repro 4C: observable effects (algebraic `perform` or I/O `print`) in
/// recursive args or scrutinees must never be dropped by eager overflow.
#[test]
fn observable_effects_in_step_stay_recursive() {
    let ir = compile(
        "effect Trace { log: fn(int) -> Unit }\n\
         fn logDec(n: int) -> int ![Arith, Trace] = {\n\
             perform Trace.log(n)\n\
             n - 1\n\
         }\n\
         fn withPerform(n: int) -> int ![Arith, Trace, div] = match n == 0 {\n\
             true  => 0\n\
             false => 5000000000000000000 + withPerform(logDec(n))\n\
         }\n\
         fn withPrint(n: int) -> int = match n == 0 {\n\
             true  => 0\n\
             false => 5000000000000000000 + withPrint({\n\
                 print(\"${n}\")\n\
                 n - 1\n\
             })\n\
         }\n\
         fn main() = {\n\
             handle Trace {\n\
                 log x => print(\"${x}\")\n\
             }\n\
             print(\"${withPerform(3)}\")\n\
             print(\"${withPrint(3)}\")\n\
         }\n",
    );
    let perf_ir = function_body(&ir, "define internal i64 @withPerform(");
    assert!(
        perf_ir.contains("call i64 @withPerform("),
        "perform in step must stay recursive to preserve effect trace:\n{perf_ir}"
    );
    let print_ir = function_body(&ir, "define internal i64 @withPrint(");
    assert!(
        print_ir.contains("call i64 @withPrint("),
        "print I/O in step must stay recursive to preserve side-effect trace:\n{print_ir}"
    );
}

/// OF-04 Repro 4D: heap-allocating match scrutinee must release temporaries (no leak).
#[test]
fn allocating_scrutinee_releases_arc_slots() {
    let ir = compile(
        "fn leakLoop(n: int) -> int = match length(toString(n)) {\n\
             1 => 0\n\
             _ => 1 + leakLoop(n - 1)\n\
         }\n\
         fn main() = print(\"${leakLoop(12)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @leakLoop(");
    assert!(
        body.contains("call i64 @leakLoop("),
        "allocating scrutinee must not enter non-releasing checked-add loop:\n{body}"
    );
}

/// Under `--arith-trace`, checked-add TCO must not reorder overflow raise sites.
#[test]
fn arith_trace_skips_eager_checked_add_reordering() {
    let ir = compile_arith_trace(
        "fn steps(n) = match n {\n\
             1 => 0\n\
             _ => 1 + steps(n - 1)\n\
         }\n\
         fn main() = print(\"${steps(5)}\")\n",
    );
    let body = function_body(&ir, "define internal i64 @steps(");
    assert!(
        body.contains("call i64 @steps("),
        "arith-trace builds must preserve exact raise-site ordering:\n{body}"
    );
}
