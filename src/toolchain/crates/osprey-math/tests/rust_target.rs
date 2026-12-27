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
        "/// The bytes to skip after `offset` to reach a multiple of `align`.\n#[must_use]\n#[inline(never)]\n",
        "pub(crate) const fn padding(offset: u64, align: u64) -> u64 {\n    rule::padding(offset, align)\n}\n#[used]\nstatic PADDING_KEPT: fn(u64, u64) -> u64 = padding;\n",
        "    #[inline]\n    pub(super) const fn padding(offset: u64, align: u64) -> u64 {\n        if align <= 1 {\n            0\n        } else {",
        "            let rest = offset.wrapping_sub(super::lean_div(offset, align).wrapping_mul(align));",
        "            if rest == 0 {\n                0\n            } else {\n                align.wrapping_sub(rest)\n            }",
        "pub(crate) const fn aligned_fits(offset: u64, align: u64) -> bool {",
        "    offset <= offset.wrapping_add(rule::padding(offset, align))\n",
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

/// [MATH-CODE-RUST] Two Lean names never become one Rust name. `xY` and `x_y` are both `x_y` in Rust, where the
/// second binding would shadow the first and the generated function would answer `6` for `keeps 5`, which Lean
/// proves is `5`. Every such pair is refused: bindings, parameters, definitions, and a binding against a definition.
#[test]
fn the_rust_target_refuses_lean_names_that_meet_in_one_rust_name() {
    let rust = |source| generate_rust("M.lean", source).expect_err("refused");
    let shadow = rust(
        "def keeps (xY : Int64) : Int64 :=\n  let x_y := xY + 1\n  if x_y == 0 then 0 else xY\n",
    );
    assert_eq!(shadow.code, Code::ShadowedName, "{shadow}");
    for part in ["`keeps`", "`xY`", "`x_y`"] {
        assert!(shadow.message.contains(part), "no {part} in: {shadow}");
    }
    let cases = [
        ("def f (aB a_b : Int64) : Int64 := aB + a_b\n", Code::ShadowedName),
        ("def f (a : Int64) : Int64 :=\n  if a == 0 then\n    let oneTwo := a\n    oneTwo\n  else\n    let one_two := a + 1\n    one_two\n", Code::ShadowedName),
        ("def fooBar (a : Int64) : Int64 := a\ndef g (foo_bar : Int64) : Int64 := fooBar foo_bar\n", Code::ShadowedName),
        ("def fooBar (a : Int64) : Int64 := a\ndef foo_bar (a : Int64) : Int64 := a + 1\n", Code::DuplicateName),
    ];
    for (source, code) in cases {
        assert_eq!(rust(source).code, code, "{source}");
    }
    let apart = "def fooBar (aB : Int64) : Int64 :=\n  let a__b := aB + 1\n  a__b\n";
    let text = generate_rust("M.lean", apart).unwrap_or_else(|refusal| panic!("{refusal}"));
    assert!(text.contains("pub(crate) const fn foo_bar(a_b: i64) -> i64 {\n    let a__b = a_b.wrapping_add(1);\n    a__b\n}"), "{text}");
}

/// [MATH-CODE-RUST] A name Rust keeps for itself or cannot spell is refused, not written: a keyword, the name of
/// a generated helper, a prime, a letter outside ASCII, a capital first letter (which would meet its lower-case twin).
#[test]
fn the_rust_target_refuses_names_rust_cannot_hold() {
    let rust = |source: &str| generate_rust("M.lean", source).expect_err("refused");
    for word in [
        "loop", "impl", "move", "ref", "crate", "dyn", "static", "yield", "leanMin", "lean_div",
        "leanMax",
    ] {
        let as_binding = rust(&format!("def f ({word} : Int64) : Int64 := {word}\n"));
        assert_eq!(as_binding.code, Code::ReservedName, "{word}: {as_binding}");
        let as_definition = rust(&format!("def {word} (a : Int64) : Int64 := a\n"));
        assert_eq!(
            as_definition.code,
            Code::ReservedName,
            "{word}: {as_definition}"
        );
    }
    for word in ["a'", "größe", "α", "Self", "Next"] {
        let refusal = rust(&format!("def f ({word} : Int64) : Int64 := {word}\n"));
        assert_eq!(refusal.code, Code::UnsupportedName, "{word}: {refusal}");
        assert!(refusal.message.contains(&format!("`{word}`")), "{refusal}");
    }
}

/// [MATH-CODE-RUST] A negative literal a wrapping method is called on carries its type inside the parentheses.
/// Without them `-5_i64.wrapping_add(a)` is `-(5 + a)`; without the type rustc refuses `(-5).wrapping_add(a)`.
#[test]
fn the_rust_target_types_a_negative_literal_it_calls_a_method_on() {
    let source = "def f (a : Int64) : Int64 := -5 + a\ndef g (a : Int64) : Int64 := -9223372036854775808 + a\ndef h (a : Int64) : Int64 := -70000 * a - -1\n";
    let text = generate_rust("M.lean", source).unwrap_or_else(|refusal| panic!("{refusal}"));
    for expected in [
        "fn f(a: i64) -> i64 {\n    (-5_i64).wrapping_add(a)\n}",
        "fn g(a: i64) -> i64 {\n    i64::MIN.wrapping_add(a)\n}",
        "fn h(a: i64) -> i64 {\n    ((-70_000_i64).wrapping_mul(a)).wrapping_sub(-1)\n}",
    ] {
        assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
    }
}
