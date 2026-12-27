//! [MATH-CODE-RUST]: the Rust the compiler's own arithmetic is generated as says what Lean says, for the signed
//! and the unsigned word, and each target refuses what it cannot hold.
use osprey_math::{generate, generate_rust, Code};

/// [MATH-CODE-RUST] The compiler's C record arithmetic is generated as Rust that spells each integer operation
/// with Lean's meaning, signed or unsigned, and a source the target cannot hold generates nothing.
#[test]
fn the_rust_target_writes_wrapping_integer_code_and_refuses_floats() {
    let source = include_str!("../../osprey-codegen/src/c_struct/layout_math.lean");
    let text =
        generate_rust("layout_math.lean", source).unwrap_or_else(|refusal| panic!("{refusal}"));
    for expected in [
        "/// The bytes to skip after `offset` to reach a multiple of `align`.\n#[must_use]\n",
        "pub(crate) const fn padding(offset: u64, align: u64) -> u64 {",
        "    if align <= 1 {\n        0\n    } else {",
        "        let rest = offset.wrapping_sub(lean_div(offset, align).wrapping_mul(align));",
        "        if rest == 0 {\n            0\n        } else {\n            align.wrapping_sub(rest)\n        }",
        "pub(crate) const fn aligned_fits(offset: u64, align: u64) -> bool {",
        "    offset <= offset.wrapping_add(padding(offset, align))\n",
        "pub(crate) const fn field_end(offset: u64, size: u64) -> u64 {\n    offset.wrapping_add(size)\n",
        "const fn lean_div(a: u64, b: u64) -> u64 {\n    if b == 0 {\n        0\n    } else {\n        a.wrapping_div(b)\n    }\n}",
    ] {
        assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
    }
    assert!(
        !text.contains("lean_min"),
        "an unused helper was written:\n{text}"
    );
    assert!(
        !text.contains("i64"),
        "a signed word in an unsigned module:\n{text}"
    );
}

/// [MATH-CODE-RUST] A signed module is written on `i64`, with a typed literal where a method is called on one.
#[test]
fn the_rust_target_writes_signed_modules_on_i64() {
    let source = "def gap (a b : Int64) : Int64 := min (0 - a) (b / 2) * -3\n";
    let text = generate_rust("Gap.lean", source).unwrap_or_else(|refusal| panic!("{refusal}"));
    for expected in [
        "pub(crate) const fn gap(a: i64, b: i64) -> i64 {",
        "    lean_min(0_i64.wrapping_sub(a), lean_div(b, 2)).wrapping_mul(-3)\n",
        "const fn lean_min(a: i64, b: i64) -> i64 {",
        "const fn lean_div(a: i64, b: i64) -> i64 {",
    ] {
        assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
    }
}

/// [MATH-CODE-RUST] The type checker's constant arithmetic: long literals are grouped, the least `int` is named,
/// and a chain of tests is written as `else if`, so the generated module passes the workspace's lints.
#[test]
fn the_rust_target_writes_the_constant_folding_rules() {
    let source = include_str!("../../osprey-types/src/arithmetic/fold_math.lean");
    let text =
        generate_rust("fold_math.lean", source).unwrap_or_else(|refusal| panic!("{refusal}"));
    for expected in [
        "pub(crate) const fn sum_fits(a: i64, b: i64) -> bool {\n    if b < 0 {\n        a >= i64::MIN.wrapping_sub(b)\n    } else {\n        a <= 9_223_372_036_854_775_807_i64.wrapping_sub(b)\n    }\n}",
        "    if a == 0 {\n        true\n    } else if a == -1 {\n        b != i64::MIN\n    } else {\n        lean_div(a.wrapping_mul(b), a) == b\n    }\n",
        "pub(crate) const fn negation(a: i64) -> i64 {\n    0_i64.wrapping_sub(a)\n}",
        "    if b == -1 {\n        0\n    } else {\n        a.wrapping_sub(lean_div(a, b).wrapping_mul(b))\n    }\n",
        "pub(crate) const fn product(a: i64, b: i64) -> i64 {\n    a.wrapping_mul(b)\n}",
    ] {
        assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
    }
    let grouped = generate_rust(
        "G.lean",
        "def big (a : Int64) : Bool := a <= 65536 && -1234567 <= a && a != 1024\n",
    )
    .unwrap_or_else(|refusal| panic!("{refusal}"));
    assert!(
        grouped.contains("    a <= 65_536 && -1_234_567 <= a && a != 1024\n"),
        "{grouped}"
    );
}

/// [MATH-CODE-RUST] [MATH-CODE-REFUSALS] What a target cannot hold is refused by name, and nothing is generated:
/// a `Float` in Rust, an unsigned word in Osprey, both integer types in one Rust module, a negative unsigned word.
#[test]
fn each_target_refuses_the_types_it_cannot_hold() {
    let rust = |source| generate_rust("M.lean", source).expect_err("refused");
    let float = rust("def half (x : Float) : Float := x / 2\n");
    assert_eq!(float.code, Code::UnsupportedType);
    assert!(
        float
            .message
            .contains("`half` cannot be Rust: it holds a `Float`"),
        "{float}"
    );
    let mixed = rust("def a (x : Int64) : Int64 := x\ndef b (x : UInt64) : UInt64 := x\n");
    assert_eq!(mixed.code, Code::UnsupportedType);
    assert!(
        mixed.message.contains("mixes `Int64` and `UInt64`"),
        "{mixed}"
    );
    let negative = rust("def below (x : UInt64) : Bool := x <= -1\n");
    assert_eq!(negative.code, Code::TypeMismatch, "{negative}");
    let unsigned = "def next (x : UInt64) : UInt64 := x + 1\n";
    let osprey = generate("Next.lean", unsigned).expect_err("refused");
    assert_eq!(osprey.code, Code::UnsupportedType);
    assert!(
        osprey
            .message
            .contains("`next` cannot be Osprey: it holds a `UInt64`"),
        "{osprey}"
    );
    assert!(generate_rust("Next.lean", unsigned).is_ok());
}
