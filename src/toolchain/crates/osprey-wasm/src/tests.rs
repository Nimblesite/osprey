//! The emitter's refusals, which no Osprey program can reach through the CLI:
//! each is fed IR directly [WASM-TARGET-DIRECT-VALID].

use crate::compile;

/// The ARC runtime module `make _runtime_wasm_direct` builds.
fn runtime() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compiler/lib/osprey_runtime_wasm_arc.wasm"
    );
    std::fs::read(path).unwrap_or_default()
}

fn main_returning(body: &str) -> String {
    format!("define i32 @main() {{\nentry:\n{body}\n}}\n")
}

#[test]
fn a_valid_unit_joins_and_an_invalid_one_is_an_error_not_a_module() {
    let runtime = runtime();
    assert!(
        runtime.starts_with(b"\0asm"),
        "build the runtime module with `make _runtime_wasm_direct`"
    );
    let good = compile(&main_returning("  ret i32 0"), &runtime);
    assert!(
        good.as_ref()
            .is_ok_and(|module| module.starts_with(b"\0asm")),
        "{good:?}"
    );
    // An `i64` returned where the signature says `i32`: the encoder writes it, the validator refuses it.
    let broken = compile(&main_returning("  ret i64 0"), &runtime);
    let error = broken.expect_err("an invalid module must not be returned");
    assert!(
        error.starts_with("the emitted WebAssembly is not valid: "),
        "{error}"
    );
    assert!(error.contains("type mismatch"), "{error}");
}

#[test]
fn unknown_forms_and_missing_symbols_are_named() {
    let runtime = runtime();
    let cases = [
        (
            main_returning("  %r = fneg x86_fp80 0.0\n  ret i32 0"),
            "x86_fp80",
        ),
        (
            main_returning("  %r = call i32 @no_such_function()\n  ret i32 %r"),
            "no_such_function",
        ),
        (main_returning("  br label %nowhere"), "nowhere"),
        (
            "define i32 @main() {\nentry:\n  ret i32 0\n".to_string(),
            "does not close",
        ),
        // A constant offset past i64 is an error, never a wrapped or zero address.
        (
            main_returning("  %p = getelementptr i32, ptr null, i64 4611686018427387904\n  %v = load i32, ptr %p\n  ret i32 %v"),
            "overflows",
        ),
        (main_returning("  ret i32 0"), ""),
    ];
    for (ir, named) in cases {
        let result = compile(&ir, &runtime);
        if named.is_empty() {
            assert!(result.is_ok(), "{result:?}");
        } else {
            let error = result.expect_err(named);
            assert!(error.contains(named), "{named}: {error}");
        }
    }
    let error = compile(&main_returning("  ret i32 0"), b"not wasm").expect_err("a broken runtime");
    assert!(
        error.starts_with("the runtime module is not readable: "),
        "{error}"
    );
}

fn scalar(body: &str) -> String {
    format!(
        "define i32 @main(i32 %a, i64 %b, float %f, double %d, ptr %p, i1 %c, half %h) {{\nentry:\n{body}\n  ret i32 0\n}}\n"
    )
}

fn compiles(ir: &str) {
    let result = compile(ir, &runtime());
    assert!(
        result
            .as_ref()
            .is_ok_and(|module| module.starts_with(b"\0asm")),
        "{result:?}"
    );
}

fn refuses(ir: &str, expected: &str) {
    let Err(error) = compile(ir, &runtime()) else {
        panic!("expected refusal: {expected}");
    };
    assert_eq!(error, expected);
}

#[test]
fn integer_float_and_conversion_instructions_have_valid_wasm_forms() {
    let bodies = [
        "%x0 = add i32 %a, 3\n  %x1 = sub i32 %x0, 2\n  %x2 = mul i32 %x1, 5\n  %x3 = sdiv i32 %x2, 3\n  %x4 = udiv i32 %x3, 2\n  %x5 = srem i32 %x4, 3\n  %x6 = urem i32 %x5, 2\n  %x7 = and i32 %x6, 6\n  %x8 = or i32 %x7, 3\n  %x9 = xor i32 %x8, 4\n  %x10 = shl i32 %x9, 1\n  %x11 = lshr i32 %x10, 1\n  %x12 = ashr i32 %x11, 1",
        "%x0 = add i64 %b, 3\n  %x1 = sub i64 %x0, 2\n  %x2 = mul i64 %x1, 5\n  %x3 = sdiv i64 %x2, 3\n  %x4 = udiv i64 %x3, 2\n  %x5 = srem i64 %x4, 3\n  %x6 = urem i64 %x5, 2\n  %x7 = and i64 %x6, 6\n  %x8 = or i64 %x7, 3\n  %x9 = xor i64 %x8, 4\n  %x10 = shl i64 %x9, 1\n  %x11 = lshr i64 %x10, 1\n  %x12 = ashr i64 %x11, 1",
        "%q = sdiv i64 %b, 8\n  %r = srem i64 %b, 16\n  %s = sdiv i64 %b, 1\n  %t = srem i64 %b, 3",
        "%x0 = fadd double %d, 1.0\n  %x1 = fsub double %x0, 2.0\n  %x2 = fmul double %x1, 3.0\n  %x3 = fdiv double %x2, 4.0\n  %x4 = frem double %x3, 2.0\n  %x5 = fneg double %x4",
        "%x0 = fadd float %f, 1.0\n  %x1 = fsub float %x0, 2.0\n  %x2 = fmul float %x1, 3.0\n  %x3 = fdiv float %x2, 4.0\n  %x4 = frem float %x3, 2.0\n  %x5 = fneg float %x4",
        "%x0 = zext i32 %a to i64\n  %x1 = sext i32 %a to i64\n  %x2 = trunc i64 %b to i8\n  %x3 = sext i8 %x2 to i32\n  %x4 = ptrtoint ptr %p to i64\n  %x5 = ptrtoint ptr %p to i32\n  %x6 = inttoptr i64 %b to ptr\n  %x7 = inttoptr i32 %a to ptr",
        "%x0 = bitcast i64 %b to double\n  %x1 = bitcast double %d to i64\n  %x2 = bitcast i32 %a to float\n  %x3 = bitcast float %f to i32\n  %x4 = bitcast i32 %a to i32\n  %x5 = fpext float %f to double\n  %x6 = fptrunc double %d to float",
        "%x0 = sitofp i32 %a to double\n  %x1 = uitofp i32 %a to double\n  %x2 = sitofp i32 %a to float\n  %x3 = uitofp i32 %a to float\n  %x4 = sitofp i64 %b to double\n  %x5 = uitofp i64 %b to double\n  %x6 = sitofp i64 %b to float\n  %x7 = uitofp i64 %b to float\n  %y0 = fptosi double %d to i32\n  %y1 = fptoui double %d to i32\n  %y2 = fptosi double %d to i64\n  %y3 = fptoui double %d to i64\n  %y4 = fptosi float %f to i32\n  %y5 = fptoui float %f to i32\n  %y6 = fptosi float %f to i64\n  %y7 = fptoui float %f to i64",
        "%x0 = fpext half %h to float\n  %x1 = fpext half %h to double\n  %x2 = fptrunc float %f to half",
        "%x0 = icmp eq i64 %b, 1\n  %x1 = icmp ne i64 %b, 1\n  %x2 = icmp slt i64 %b, 1\n  %x3 = icmp sle i64 %b, 1\n  %x4 = icmp sgt i64 %b, 1\n  %x5 = icmp sge i64 %b, 1\n  %x6 = icmp ult i64 %b, 1\n  %x7 = icmp ule i64 %b, 1\n  %x8 = icmp ugt i64 %b, 1\n  %x9 = icmp uge i64 %b, 1",
        "%x0 = icmp eq i32 %a, 1\n  %x1 = icmp ne i32 %a, 1\n  %x2 = icmp slt i32 %a, 1\n  %x3 = icmp sle i32 %a, 1\n  %x4 = icmp sgt i32 %a, 1\n  %x5 = icmp sge i32 %a, 1\n  %x6 = icmp ult i32 %a, 1\n  %x7 = icmp ule i32 %a, 1\n  %x8 = icmp ugt i32 %a, 1\n  %x9 = icmp uge i32 %a, 1\n  %s = select i1 %c, i32 %a, i32 9",
        "%x0 = fcmp oeq double %d, 1.0\n  %x1 = fcmp ogt double %d, 1.0\n  %x2 = fcmp oge double %d, 1.0\n  %x3 = fcmp olt double %d, 1.0\n  %x4 = fcmp ole double %d, 1.0\n  %x5 = fcmp une double %d, 1.0\n  %x6 = fcmp ueq double %d, 1.0\n  %x7 = fcmp ugt double %d, 1.0\n  %x8 = fcmp uge double %d, 1.0\n  %x9 = fcmp ult double %d, 1.0\n  %x10 = fcmp ule double %d, 1.0\n  %x11 = fcmp one double %d, 1.0\n  %x12 = fcmp ord double %d, 1.0\n  %x13 = fcmp uno double %d, 1.0",
        "%x0 = fcmp oeq float %f, 1.0\n  %x1 = fcmp ogt float %f, 1.0\n  %x2 = fcmp oge float %f, 1.0\n  %x3 = fcmp olt float %f, 1.0\n  %x4 = fcmp ole float %f, 1.0\n  %x5 = fcmp une float %f, 1.0\n  %x6 = fcmp ueq float %f, 1.0\n  %x7 = fcmp ugt float %f, 1.0\n  %x8 = fcmp uge float %f, 1.0\n  %x9 = fcmp ult float %f, 1.0\n  %x10 = fcmp ule float %f, 1.0\n  %x11 = fcmp one float %f, 1.0\n  %x12 = fcmp ord float %f, 1.0\n  %x13 = fcmp uno float %f, 1.0",
        "%x = bitcast half %h to i16\n  %a0 = select i1 %c, i64 undef, i64 1\n  %a1 = select i1 %c, float undef, float 1.0\n  %a2 = select i1 %c, double undef, double 1.0",
    ];
    for body in bodies {
        compiles(&scalar(body));
    }
}

#[test]
fn memory_intrinsics_and_calls_cover_their_widths_and_calling_forms() {
    let bodies = [
        "%p0 = alloca i8\n  %p1 = alloca i16\n  %p2 = alloca half\n  %p3 = alloca i32\n  %p4 = alloca i64\n  %p5 = alloca float\n  %p6 = alloca double\n  store i8 1, ptr %p0\n  store i16 2, ptr %p1\n  store half 3, ptr %p2\n  store i32 %a, ptr %p3\n  store i64 %b, ptr %p4\n  store float %f, ptr %p5\n  store double %d, ptr %p6\n  %v0 = load i8, ptr %p0\n  %v1 = load i16, ptr %p1\n  %v2 = load half, ptr %p2\n  %v3 = load i32, ptr %p3\n  %v4 = load i64, ptr %p4\n  %v5 = load float, ptr %p5\n  %v6 = load double, ptr %p6\n  call void @llvm.lifetime.start.p0(i64 1, ptr %p0)\n  call void @llvm.lifetime.start.p0(i64 2, ptr %p1)\n  call void @llvm.lifetime.start.p0(i64 2, ptr %p2)\n  call void @llvm.lifetime.start.p0(i64 4, ptr %p3)\n  call void @llvm.lifetime.start.p0(i64 8, ptr %p4)\n  call void @llvm.lifetime.start.p0(i64 4, ptr %p5)\n  call void @llvm.lifetime.start.p0(i64 8, ptr %p6)",
        "%slot = alloca i32\n  store i32 %a, ptr %slot\n  %v = load i32, ptr %slot\n  %q = getelementptr [4 x i64], ptr null, i32 0, i64 %b\n  %r = getelementptr {i32, i64}, ptr null, i32 0, i32 1\n  %s = getelementptr i32, ptr null, i32 2\n  store i32 7, ptr null\n  call void @llvm.memcpy.p0.p0.i64(ptr null, ptr null, i64 %b)\n  call void @llvm.memset.p0.i64(ptr null, i8 0, i64 %b)",
        "%x0 = call {i32, i1} @llvm.sadd.with.overflow.i32(i32 %a, i32 %a)\n  %x1 = extractvalue i32 %x0, 0\n  %x2 = call {i64, i1} @llvm.ssub.with.overflow.i64(i64 %b, i64 %b)\n  %x3 = call {i8, i1} @llvm.smul.with.overflow.i8(i8 2, i8 3)\n  %x4 = call {i32, i1} @llvm.uadd.with.overflow.i32(i32 %a, i32 %a)\n  %x5 = call {i64, i1} @llvm.usub.with.overflow.i64(i64 %b, i64 %b)\n  %x6 = call {i8, i1} @llvm.umul.with.overflow.i8(i8 2, i8 3)",
        "%x0 = call {i64, i1} @llvm.sadd.with.overflow.i64(i64 %b, i64 %b)\n  %x1 = call {i32, i1} @llvm.ssub.with.overflow.i32(i32 %a, i32 %a)\n  %x2 = call {i64, i1} @llvm.smul.with.overflow.i64(i64 %b, i64 %b)\n  %x3 = call {i64, i1} @llvm.uadd.with.overflow.i64(i64 %b, i64 %b)\n  %x4 = call {i32, i1} @llvm.usub.with.overflow.i32(i32 %a, i32 %a)\n  %x5 = call {i64, i1} @llvm.umul.with.overflow.i64(i64 %b, i64 %b)",
        "%x0 = call i8 @llvm.sadd.sat.i8(i8 2, i8 3)\n  %x1 = call i64 @llvm.ssub.sat.i64(i64 %b, i64 %b)\n  %x2 = call i32 @llvm.uadd.sat.i32(i32 %a, i32 %a)\n  %x3 = call i64 @llvm.usub.sat.i64(i64 %b, i64 %b)\n  %m0 = call i32 @llvm.smin.i32(i32 %a, i32 1)\n  %m1 = call i64 @llvm.smax.i64(i64 %b, i64 2)\n  %m2 = call i32 @llvm.umin.i32(i32 %a, i32 3)\n  %m3 = call i64 @llvm.umax.i64(i64 %b, i64 4)",
        "%x0 = call double @llvm.sqrt.f64(double %d)\n  %x1 = call double @llvm.fabs.f64(double %d)\n  %x2 = call double @llvm.floor.f64(double %d)\n  %x3 = call double @llvm.ceil.f64(double %d)\n  %x4 = call double @llvm.trunc.f64(double %d)\n  %x5 = call double @llvm.rint.f64(double %d)\n  %x6 = call double @llvm.nearbyint.f64(double %d)\n  %x7 = call double @llvm.roundeven.f64(double %d)\n  %x8 = call double @llvm.copysign.f64(double %d, double %d)\n  %x9 = call double @llvm.minnum.f64(double %d, double %d)\n  %x10 = call double @llvm.maxnum.f64(double %d, double %d)",
        "%x0 = call float @llvm.sqrt.f32(float %f)\n  %x1 = call float @llvm.fabs.f32(float %f)\n  %x2 = call float @llvm.floor.f32(float %f)\n  %x3 = call float @llvm.ceil.f32(float %f)\n  %x4 = call float @llvm.trunc.f32(float %f)\n  %x5 = call float @llvm.rint.f32(float %f)\n  %x6 = call float @llvm.nearbyint.f32(float %f)\n  %x7 = call float @llvm.roundeven.f32(float %f)\n  %x8 = call float @llvm.copysign.f32(float %f, float %f)\n  %x9 = call float @llvm.minnum.f32(float %f, float %f)\n  %x10 = call float @llvm.maxnum.f32(float %f, float %f)",
        "%x0 = call double @llvm.pow.f64(double %d, double %d)\n  %x1 = call double @llvm.exp.f64(double %d)\n  %x2 = call double @llvm.exp2.f64(double %d)\n  %x3 = call double @llvm.log.f64(double %d)\n  %x4 = call double @llvm.log2.f64(double %d)\n  %x5 = call double @llvm.log10.f64(double %d)\n  %x6 = call double @llvm.sin.f64(double %d)\n  %x7 = call double @llvm.cos.f64(double %d)\n  %x8 = call double @llvm.tan.f64(double %d)\n  %x9 = call double @llvm.round.f64(double %d)\n  %y = call float @llvm.pow.f32(float %f, float %f)",
        "call void @llvm.trap()",
        "unreachable",
        "%x = call i32 @llvm.expect.i32(i32 %a, i32 0)\n  call void @llvm.lifetime.start.p0(i64 4, ptr null)\n  call void @llvm.dbg.value(i32 %a, i32 0, i32 0)\n  call void @llvm.assume(i1 %c)\n  call void @llvm.donothing()",
    ];
    for body in bodies {
        compiles(&scalar(body));
    }
    compiles(
        "define i32 @main(i32 %a) {\nentry:\n  %r = call i32 %p(i32 %a)\n  ret i32 %r\n}\n"
            .replace("%p(i32", "%a(i32")
            .as_str(),
    );
    compiles("declare i32 @printf(ptr, ...)\ndefine i32 @main(i32 %a, i64 %b, float %f, double %d, ptr %p) {\nentry:\n  %r = call i32 (ptr, ...) @printf(ptr null, i32 %a, i64 %b, float %f, double %d)\n  call i32 (ptr, ...) @printf(ptr null, i32 %a)\n  call i32 @printf(ptr null, i32 %a)\n  call void (ptr, ...) %p(ptr null, i32 %a)\n  ret i32 0\n}\n");
}

#[test]
fn globals_control_flow_and_tail_calls_are_emitted_and_validated() {
    compiles("@bytes = constant [4 x i8] c\"a\\00b\\FF\", align 4\n@number = global i64 42\n@single = global float 1.5\n@wide = global double 0x3FF0000000000000\n@aggregate = global {i8, i64} {i8 1, i64 2}\n@array = global [2 x i32] [i32 3, i32 4]\n@address = global ptr @number\n@cast = global ptr bitcast (ptr @number to ptr)\n@offset = global ptr getelementptr (i32, ptr @array, i32 1)\n@zero = global {i32, i64} zeroinitializer\n@\"quoted.name\" = global i32 9\n@first = global ptr @main\n@second = global ptr @main\n%pair = type {i32, i64}\n@named = global %pair {i32 5, i64 6}\ndefine i32 @main() {\nentry:\n  %v = load i32, ptr @quoted.name\n  ret i32 %v\n}\n");
    compiles("define i32 @main(i32 %a, i1 %c) {\nentry:\n  br i1 %c, label %left, label %right\nleft:\n  br label %merge\nright:\n  br label %merge\nmerge:\n  %v = phi i32 [%a, %left], [7, %right]\n  switch i32 %v, label %done [i32 1, label %one i32 2, label %two]\none:\n  br label %done\ntwo:\n  br label %done\ndone:\n  ret i32 %v\n}\n");
    compiles("define i32 @main(i32 %a) {\nentry:\n  br label %loop\nloop:\n  %v = phi i32 [%a, %entry], [%next, %loop]\n  %next = add i32 %v, 1\n  %c = icmp slt i32 %next, 10\n  br i1 %c, label %loop, label %done\ndone:\n  ret i32 %v\n}\n");
    compiles("define i32 @main(i32 %a) {\nentry:\n  br label %loop\nloop:\n  %next = add i32 %a, 1\n  %c = icmp slt i32 %next, 10\n  br i1 %c, label %loop, label %done\ndone:\n  ret i32 %next\n}\n");
    compiles("@osprey_direct_entry = external global ptr\ndefine i64 @main() {\nentry:\n  %p = load ptr, ptr @osprey_direct_entry\n  ret i64 @osprey_direct_entry\n}\n");
    compiles("@g = global i32 1\ndefine i64 @main() {\nentry:\n  ret i64 @g\n}\n");
    compiles("define i32 @main(i32 (i32 (i32)*)* %p) {\nentry:\n  ret i32 0\n}\n");
    compiles("define noinline i32 @count(i32 %n) {\nentry:\n  %c = icmp eq i32 %n, 0\n  br i1 %c, label %done, label %again\nagain:\n  %next = sub i32 %n, 1\n  %r = call i32 @count(i32 %next)\n  br label %done\ndone:\n  %v = phi i32 [0, %entry], [%r, %again]\n  ret i32 %v\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @count(i32 3)\n  ret i32 %r\n}\n");
}

#[test]
fn malformed_ir_is_refused_at_its_precise_parser_branch() {
    let cases = [
        ("%x =", "line 3: expected a word, found None: `%x =`"),
        ("br label 4", "line 3: expected a local, found Some(Number(\"4\")): `br label 4`"),
        ("%x = alloca [i32]", "line 3: expected an array length, found Some(Word(\"i32\")): `%x = alloca [i32]`"),
        ("%x = alloca [2 y i32]", "line 3: expected `x` in an array type: `%x = alloca [2 y i32]`"),
        ("ret i32 nope", "line 3: unknown constant `nope`: `ret i32 nope`"),
        ("ret i32", "line 3: expected a value, found None: `ret i32`"),
        ("%x = zext i32 1 i64", "line 3: expected `to` in zext: `%x = zext i32 1 i64`"),
        ("%x = extractvalue {i32} zeroinitializer, nope", "line 3: expected a field index, found Some(Word(\"nope\")): `%x = extractvalue {i32} zeroinitializer, nope`"),
        ("switch i32 0, label %done [i32 null, label %done]\ndone:\n  ret i32 0", "line 3: a switch case must be an integer, found Zero: `switch i32 0, label %done [i32 null, label %done]`"),
        ("freeze i32 0", "line 3: unknown instruction `freeze`: `freeze i32 0`"),
        ("ret double 0xXYZ", "line 3: `0xXYZ`: invalid digit found in string: `ret double 0xXYZ`"),
        ("ret double nope", "line 3: unknown constant `nope`: `ret double nope`"),
        ("ret i32 999999999999999999999999999999999999999", "line 3: `999999999999999999999999999999999999999`: number too large to fit in target type: `ret i32 999999999999999999999999999999999999999`"),
        ("ret i32 bitcast (i32 0 i64)", "line 3: expected `to` in a constant bitcast: `ret i32 bitcast (i32 0 i64)`"),
    ];
    for (body, expected) in cases {
        refuses(&main_returning(body), expected);
    }
    refuses(
        "define i32 main() {\n}\n",
        "line 1: expected a function name, found Some(Word(\"main\")): `define i32 main() {`",
    );
    refuses(
        "%t = nope i32\n",
        "line 1: expected `type`: `%t = nope i32`",
    );
    refuses("@g = global i32 0, align -1\n", "line 1: global alignment `-1` is not a number: invalid digit found in string: `@g = global i32 0, align -1`");
    refuses(
        "@g = i32 0\n",
        "line 1: expected `global` or `constant`, found Some(Word(\"i32\")): `@g = i32 0`",
    );
}

#[test]
fn unsupported_lowering_and_shapes_are_refused_without_a_module() {
    let cases = [
        ("%x = add i32 %missing, 1", "in `main`: `main` uses the undefined value `%missing`"),
        ("ret i32 [i32 1]", "in `main`: `main`: an aggregate constant is not a value"),
        ("%x = load i32, ptr 4294967296", "in `main`: address 4294967296 does not fit wasm32: number too large to fit in target type"),
        ("%x = load i32, ptr bitcast (double 1.0 to ptr)", "in `main`: `Float(1.0)` is not an address"),
        ("%x = getelementptr {i32, i32}, ptr null, i32 0, i32 %missing", "in `main`: a struct field index must be a constant"),
        ("%x = getelementptr {i32, i32}, ptr null, i32 0, i32 2", "in `main`: a field index is out of range"),
        ("%x = getelementptr i32, ptr null, i32 0, i32 1", "in `main`: cannot index into Int(32)"),
        ("%x = getelementptr i32, ptr null, i128 170141183460469231731687303715884105727", "in `main`: element index 170141183460469231731687303715884105727 does not fit wasm32: number too large to fit in target type"),
        ("%x = extractvalue {i32} zeroinitializer, 0", "in `main`: extractvalue reads only a call's result"),
        ("%x = zext float 1.0 to double", "in `main`: no conversion `zext` from F32 to F64"),
        ("%x = add double 1.0, 2.0", "in `main`: no float `add`"),
        ("%x = fadd i32 1, 2", "in `main`: no integer `fadd`"),
        ("%x = icmp wat i32 1, 2", "in `main`: no comparison `wat`"),
        ("%x = fcmp wat double 1.0, 2.0", "in `main`: no float comparison `wat`"),
        ("call i32 @llvm.expect.i32()", "in `main`: llvm.expect needs a value"),
        ("call void @llvm.unknown()", "in `main`: the intrinsic `llvm.unknown` has no wasm form yet"),
        ("call void @llvm.sadd.with.overflow.i32(i32 1, i32 2)", "in `main`: an overflow check must bind its result"),
        ("%x = call {i32, i1} @llvm.sadd.with.overflow.i32(i32 1)", "in `main`: an overflow check takes two operands"),
        ("%x = call i32 @llvm.smin.i32(i32 1)", "in `main`: llvm.smin takes two values"),
    ];
    for (body, expected) in cases {
        refuses(&scalar(body), expected);
    }
    refuses(
        "@g = global i32 %local\ndefine i32 @main() {\nentry:\n  ret i32 0\n}\n",
        "global `@g`: cannot place Local(\"local\") in a Int(32)",
    );
    refuses(
        "@missing = external global i32\ndefine i32 @main() {\nentry:\n  ret i32 0\n}\n",
        "the runtime module has no data symbol `missing`",
    );
    refuses(
        "define {i32, i32} @main() {\nentry:\n  ret {i32, i32} zeroinitializer\n}\n",
        "`main` returns a Struct([Int(32), Int(32)]), which has no wasm form",
    );
    refuses(
        "define i32 @main({i32} %x) {\nentry:\n  ret i32 0\n}\n",
        "`main` takes a Struct([Int(32)]), which has no wasm form",
    );
    refuses("define i32 @main() {\n}\n", "in `main`: no such block");
    refuses(
        "@g = global i256 0\ndefine i32 @main() {\nentry:\n  ret i32 0\n}\n",
        "global `@g`: the integer 0 has 32 bytes, more than 16",
    );
    refuses("define i32 @main(i1 %c) {\nentry:\n  br i1 %c, label %a, label %b\na:\n  br label %b\nb:\n  br label %a\n}\n", "`main` has a loop with two entries, which has no structured form");
    refuses("define i32 @main(i32 %a, i32 %b) {\nentry:\n  switch i32 %a, label %third [i32 1, label %left i32 2, label %right]\nleft:\n  br label %merge\nright:\n  br label %merge\nthird:\n  br label %merge\nmerge:\n  %v = phi i32 [%a, %left], [%b, %right]\n  ret i32 %v\n}\n", "in `main`: phi `%v` has no value from `third`");
}

#[test]
fn folding_inlining_and_more_tail_shapes_preserve_valid_modules() {
    let folded = [
        "%wide = icmp eq i128 1, 1\n  %c0 = icmp eq i8 -1, 255\n  %c1 = icmp ne i8 -1, 255\n  %c2 = icmp slt i8 -1, 1\n  %c3 = icmp sle i8 -1, 1\n  %c4 = icmp sgt i8 1, -1\n  %c5 = icmp sge i8 1, -1\n  %c6 = icmp ult i8 1, 255\n  %c7 = icmp ule i8 1, 255\n  %c8 = icmp ugt i8 255, 1\n  %c9 = icmp uge i8 255, 1\n  %a0 = and i32 6, 3\n  %a1 = or i32 6, 3\n  %a2 = xor i32 6, 3\n  %s = select i1 true, i32 7, i32 8\n  ret i32 %s",
        "switch i32 2, label %other [i32 1, label %one i32 2, label %two]\none:\n  ret i32 1\ntwo:\n  br i1 true, label %done, label %dead\ndead:\n  ret i32 9\nother:\n  ret i32 3\ndone:\n  ret i32 2",
        "switch i32 3, label %other [i32 1, label %one i32 2, label %two]\none:\n  ret i32 1\ntwo:\n  ret i32 2\nother:\n  ret i32 3",
    ];
    for body in folded {
        compiles(&main_returning(body));
    }
    compiles("define i32 @main(i32 %a) {\nentry:\n  %x = and i32 %a, 0\n  %y = and i32 -1, %a\n  %z = or i32 0, %a\n  %s = select i1 false, i32 %x, i32 %z\n  ret i32 %s\n}\n");
    compiles("define i32 @identity(i32 %x) {\nentry:\n  ret i32 %x\n}\ndefine i32 @twice(i32 %x) {\nentry:\n  %r = call i32 @identity(i32 %x)\n  switch i32 %r, label %other [i32 0, label %zero]\nzero:\n  br label %done\nother:\n  br label %done\ndone:\n  %v = phi i32 [0, %zero], [%x, %other]\n  ret i32 %v\n}\ndefine void @noop() {\nentry:\n  ret void\n}\ndefine i32 @main(i32 %a) {\nentry:\n  call void @noop()\n  %r = call i32 @twice(i32 %a)\n  br label %done\ndone:\n  %v = phi i32 [%r, %entry]\n  ret i32 %v\n}\n");
    let tails = [
        "define noinline void @recur(i32 %n) {\nentry:\n  call void @recur(i32 %n)\n  br label %done\ndone:\n  ret void\n}\ndefine void @main() {\nentry:\n  call void @recur(i32 1)\n  ret void\n}\n",
        "define noinline i32 @recur(i32 %n) {\nentry:\n  %r = call i32 @recur(i32 %n)\n  br label %middle\nmiddle:\n  br label %done\ndone:\n  ret i32 %r\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @recur(i32 1)\n  ret i32 %r\n}\n",
        "define noinline i32 @recur(i32 %n) {\nentry:\n  %r = call i32 @recur(i32 %n)\n  br label %done\ndone:\n  ret i32 0\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @recur(i32 1)\n  ret i32 %r\n}\n",
        "define noinline i32 @recur(i32 %n) {\nentry:\n  %r = call i32 @recur(i32 %n)\n  br label %done\ndone:\n  %v = phi i32 [0, %entry]\n  ret i32 %v\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @recur(i32 1)\n  ret i32 %r\n}\n",
        "define noinline i32 @recur(i32 %n) {\nentry:\n  %r = call i32 @recur(i32 %n)\n  br label %done\ndone:\n  %v = add i32 %r, 1\n  ret i32 %v\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @recur(i32 1)\n  ret i32 %r\n}\n",
        "define noinline i32 @recur(i32 %n, i1 %c) {\nentry:\n  br i1 %c, label %call, label %base\ncall:\n  %r = call i32 @recur(i32 %n, i1 %c)\n  br label %done\nbase:\n  br label %done\ndone:\n  %v = phi i32 [0, %call], [%n, %base]\n  ret i32 %v\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @recur(i32 1, i1 true)\n  ret i32 %r\n}\n",
        "define noinline i32 @recur(i32 %n) {\nentry:\n  %r = call i32 @recur(i32 %n)\n  br label %cycle\ncycle:\n  br label %cycle\n}\ndefine i32 @main() {\nentry:\n  %r = call i32 @recur(i32 1)\n  ret i32 %r\n}\n",
    ];
    for ir in tails {
        compiles(ir);
    }
    refuses(
        "define i32 @main() {\nentry:\n  %r = call i32 @main()\n  br label %nowhere\n}\n",
        "no block `nowhere`",
    );
    compiles("source_filename = \"direct\"\ndefine i32 @main() {\n\n  ; an empty line and comment are ignored\n  ret i32 0\n  %ignored = add i32 1, 2\n}\n");
    compiles("define i32 @main(i32 %a, i32 %b, i1 %c) {\nentry:\n  br label %loop\nloop:\n  %v = phi i32 [%a, %entry], [%v, %loop], [%b, %other]\n  br i1 %c, label %loop, label %other\nother:\n  br i1 %c, label %loop, label %done\ndone:\n  ret i32 %v\n}\n");
    refuses(
        "define i32 @main() {\nentry:\n  br i1 true, label %missing, label %other\n}\n",
        "no block `missing`",
    );
}

#[test]
fn malformed_strings_and_more_parser_edges_name_their_input() {
    refuses("@g = global [2 x i8] c\"a\\XY\"\n", "line 1: the string escape `\\XY` is not two hex digits: invalid digit found in string: `@g = global [2 x i8] c\"a\\XY\"`");
    refuses(
        "@g = global [2 x i8] c\"ab\n",
        "line 1: the string `c\"ab` has no closing quote: `@g = global [2 x i8] c\"ab`",
    );
    let cases = [
        (
            "%x = add i32 1 2",
            "line 3: expected `,` at Some(Number(\"2\")): `%x = add i32 1 2`",
        ),
        (
            "%x = alloca nope",
            "line 3: unknown type `nope`: `%x = alloca nope`",
        ),
        (
            "%x = alloca",
            "line 3: expected a type, found None: `%x = alloca`",
        ),
        (
            "%x = alloca [2 x i32",
            "line 3: expected `]` at None: `%x = alloca [2 x i32`",
        ),
        (
            "ret double 1.2.3",
            "line 3: `1.2.3`: invalid float literal: `ret double 1.2.3`",
        ),
        (
            "ret i32 add",
            "line 3: unknown constant `add`: `ret i32 add`",
        ),
        (
            "br i1 true, %yes, label %no",
            "line 3: expected `label`, found Some(Local(\"yes\")): `br i1 true, %yes, label %no`",
        ),
        (
            "%x = frobnicate i32 0",
            "line 3: unknown instruction `frobnicate`: `%x = frobnicate i32 0`",
        ),
    ];
    for (body, expected) in cases {
        refuses(&main_returning(body), expected);
    }
    refuses("define i32 @main(i32 %a) {\nentry:\n  %r = call i32 @llvm.sadd(i32 %a, i32 %a)\n  ret i32 0\n}\n", "in `main`: `llvm.sadd` is not an arithmetic intrinsic");
    refuses(
        "define i32 @main(i32 (\n",
        "line 1: expected a type, found Some(Punct('(')): `define i32 @main(i32 (`",
    );
    refuses(
        "define i32 @main() {\nentry:\n  %x = add i128 1, 2\n  ret i32 0\n}\n",
        "`main`: a value of type Int(128) has no wasm form",
    );
}

#[test]
fn malformed_runtime_sections_are_errors_not_panics() {
    let mut imports = wasm_encoder::ImportSection::new();
    let global = wasm_encoder::GlobalType {
        val_type: wasm_encoder::ValType::I32,
        mutable: false,
        shared: false,
    };
    let _ = imports.import("host", "global", wasm_encoder::EntityType::Global(global));
    let mut module = wasm_encoder::Module::new();
    let _ = module.section(&imports);
    let error =
        compile(&main_returning("  ret i32 0"), &module.finish()).expect_err("non-function import");
    assert_eq!(
        error,
        "the runtime module is not readable: it imports something that is not a function"
    );
    let error = compile(
        &main_returning("  ret i32 0"),
        &wasm_encoder::Module::new().finish(),
    )
    .expect_err("missing table");
    assert_eq!(
        error,
        "the runtime module is not readable: it has no function table"
    );

    let mut globals = wasm_encoder::GlobalSection::new();
    let _ = globals.global(global, &wasm_encoder::ConstExpr::i64_const(0));
    let mut module = wasm_encoder::Module::new();
    let _ = module.section(&globals);
    let _ = module.section(&wasm_encoder::DataCountSection { count: 0 });
    let error =
        compile(&main_returning("  ret i32 0"), &module.finish()).expect_err("non-i32 global");
    assert_eq!(
        error,
        "the runtime module is not readable: it has no function table"
    );

    let table = wasm_encoder::TableType {
        element_type: wasm_encoder::RefType::FUNCREF,
        table64: false,
        minimum: 1,
        maximum: None,
        shared: false,
    };
    let mut tables = wasm_encoder::TableSection::new();
    let _ = tables.table(table);
    let mut elements = wasm_encoder::ElementSection::new();
    let expressions = wasm_encoder::Elements::Expressions(
        wasm_encoder::RefType::FUNCREF,
        vec![wasm_encoder::ConstExpr::ref_func(0)].into(),
    );
    let _ = elements.active(None, &wasm_encoder::ConstExpr::i32_const(0), expressions);
    let mut module = wasm_encoder::Module::new();
    let _ = module.section(&tables);
    let _ = module.section(&elements);
    let error =
        compile(&main_returning("  ret i32 0"), &module.finish()).expect_err("expression elements");
    assert_eq!(
        error,
        "the runtime module is not readable: an element segment holds expressions"
    );

    let mut exports = wasm_encoder::ExportSection::new();
    let _ = exports.export("_start", wasm_encoder::ExportKind::Func, 99);
    let mut module = wasm_encoder::Module::new();
    let _ = module.section(&tables);
    let _ = module.section(&exports);
    let error =
        compile(&main_returning("  ret i32 0"), &module.finish()).expect_err("out-of-range export");
    assert_eq!(
        error,
        "the runtime module has no function `malloc`, so the program cannot call it"
    );

    let mut runtime = runtime();
    let name = b"osprey_direct_entry";
    let at = runtime
        .windows(name.len())
        .position(|window| window == name)
        .expect("the runtime exports its entry pointer");
    let Some(byte) = runtime.get_mut(at) else {
        panic!("the export name is inside the runtime");
    };
    *byte = b'X';
    let error =
        compile(&main_returning("  ret i32 0"), &runtime).expect_err("missing entry pointer");
    assert_eq!(
        error,
        "cannot join the runtime module: it has no `osprey_direct_entry`"
    );
}

fn exports_of(bytes: &[u8]) -> std::collections::BTreeSet<String> {
    wasmparser::Parser::new(0)
        .parse_all(bytes)
        .filter_map(|section| match section.expect("read compiled section") {
            wasmparser::Payload::ExportSection(exports) => Some(exports),
            _ => None,
        })
        .flatten()
        .map(|export| export.expect("read compiled export").name.to_owned())
        .collect()
}

#[test]
fn exported_guest_functions_and_runtime_symbols_survive_dead_code_elimination() {
    use crate::{compile_with_exports, Export};
    let runtime = runtime();
    let ir =
        main_returning("  ret i32 0") + "define i64 @guest_dispatch() {\nentry:\n  ret i64 42\n}\n";
    let exports = [
        Export {
            name: "dispatch",
            symbol: "guest_dispatch",
        },
        Export {
            name: "free",
            symbol: "free",
        },
    ];
    let module = compile_with_exports(&ir, &runtime, &exports).expect("exports link");
    assert_eq!(
        exports_of(&module),
        ["_start", "dispatch", "free", "memory"]
            .map(str::to_owned)
            .into()
    );
    let missing = [Export {
        name: "dispatch",
        symbol: "missing",
    }];
    let error = compile_with_exports(&ir, &runtime, &missing).expect_err("missing guest function");
    assert!(error.contains("missing"), "{error}");
}

#[test]
fn ferroui_host_imports_and_web_exports_link_and_refuse_invalid_signatures() {
    use crate::{compile_web, is_ferroui_extern, is_ferroui_import};
    assert!(is_ferroui_import("ferro_abi_version"));
    assert!(!is_ferroui_import("ferro_not_a_real_symbol"));
    assert!(!is_ferroui_import("osprey_ffi_cell"));
    assert!(is_ferroui_extern("ferro_abi_version"));
    assert!(is_ferroui_extern("osprey_ffi_cell"));
    assert!(!is_ferroui_extern("not_a_ferroui_extern"));

    let runtime = runtime();
    let ir = concat!(
        "declare i32 @ferro_abi_version()\n",
        "declare void @ferro_frame_begin()\n",
        "declare i32 @ferro_frame_close()\n",
        "declare i32 @ferro_release(i64)\n",
        "define i32 @main() {\nentry:\n",
        "  call void @ferro_frame_begin()\n",
        "  %v = call i32 @ferro_abi_version()\n",
        "  %c = call i32 @ferro_frame_close()\n",
        "  %r = call i32 @ferro_release(i64 0)\n",
        "  ret i32 %v\n}\n",
        "define i64 @guest_dispatch(ptr %msg) {\nentry:\n  ret i64 0\n}\n",
    );
    let plain = compile(ir, &runtime).expect("FerroUI imports link into plain wasm");
    let ferroui_imports: std::collections::BTreeSet<String> = wasmparser::Parser::new(0)
        .parse_all(&plain)
        .filter_map(|section| match section.expect("section") {
            wasmparser::Payload::ImportSection(reader) => Some(reader.into_imports()),
            _ => None,
        })
        .flatten()
        .filter_map(|import| {
            let import = import.expect("import");
            (import.module == "ferroui").then(|| import.name.to_owned())
        })
        .collect();
    assert_eq!(
        ferroui_imports,
        [
            "ferro_abi_version",
            "ferro_frame_begin",
            "ferro_frame_close",
            "ferro_release"
        ]
        .map(str::to_owned)
        .into()
    );
    assert_eq!(
        exports_of(&plain),
        ["__indirect_function_table", "_start", "memory", "osp_alloc"]
            .map(str::to_owned)
            .into()
    );

    let web = compile_web(ir, &runtime, "guest_dispatch").expect("compile_web links FerroUI + web");
    assert_eq!(
        exports_of(&web),
        [
            "__indirect_function_table",
            "_start",
            "memory",
            "osp_alloc",
            "osp_release",
            "osprey_web_dispatch",
        ]
        .map(str::to_owned)
        .into()
    );

    let bad_param = concat!(
        "declare i32 @ferro_release({i32})\n",
        "define i32 @main() {\nentry:\n  %r = call i32 @ferro_release({i32} zeroinitializer)\n  ret i32 %r\n}\n",
    );
    let err = compile(bad_param, &runtime).expect_err("non-wasm FerroUI param rejected");
    assert!(
        err.contains("ferro_release") && err.contains("no wasm form"),
        "{err}"
    );

    let bad_ret = concat!(
        "declare {i32, i32} @ferro_abi_version()\n",
        "define i32 @main() {\nentry:\n  %r = call {i32, i32} @ferro_abi_version()\n  ret i32 0\n}\n",
    );
    let err = compile(bad_ret, &runtime).expect_err("non-wasm FerroUI return rejected");
    assert!(
        err.contains("ferro_abi_version") && err.contains("no wasm form"),
        "{err}"
    );
}
