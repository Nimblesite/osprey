//! [MATH-CODE-LLVM]: what the LLVM target writes from a Lean definition, and what it refuses. That the shipped
//! operations answer what exact arithmetic answers is tested where they are built, in `osprey-codegen`.
use osprey_math::{generate_llvm, Code};

const HEAD: &str = "import llvm_ops\nopen Llvm\nnamespace codegen.M\n/-- Doc. -/\n";

fn source(definition: &str) -> String {
    format!("{HEAD}{definition}\nend codegen.M\n")
}

#[test]
fn a_definition_over_w_is_written_at_every_width_and_one_over_a_width_once() {
    let written = |definition: &str| {
        generate_llvm("M.lean", &source(definition)).unwrap_or_else(|refusal| panic!("{refusal}"))
    };
    let every = written(
        "@[inline] def add (a b : BitVec w) : BitVec w × Bool := (a + b, a.saddOverflow b)",
    );
    for width in [8, 16, 32, 64] {
        for expected in [
            format!("symbol: \"osp.M.add.i{width}\""),
            format!("%r.0 = call {{ i{width}, i1 }} @llvm.sadd.with.overflow.i{width}(i{width} %a, i{width} %b)"),
            format!("Some(\"declare {{ i{width}, i1 }} @llvm.sadd.with.overflow.i{width}(i{width}, i{width})\")"),
        ] {
            assert!(every.contains(&expected), "missing `{expected}` in:\n{every}");
        }
    }
    let one =
        written("@[noinline] def same (a b : BitVec 64) : Bool := if a = b then true else false");
    assert_eq!(one.matches("symbol: \"").count(), 1, "{one}");
    assert!(one.contains("noinline cold"), "{one}");
    assert!(one.contains("icmp eq i64 %a, %b"), "{one}");
}

#[test]
fn what_the_llvm_target_cannot_write_is_refused_by_name() {
    let cases = [
        // An overflow test beside another operation, on other operands, or with the operands turned round.
        (
            "@[inline] def f (a b : BitVec w) : BitVec w × Bool := (a - b, a.saddOverflow b)",
            Code::UnsupportedTerm,
            "saddOverflow",
        ),
        (
            "@[inline] def f (a b : BitVec w) : BitVec w × Bool := (a + a, a.saddOverflow b)",
            Code::UnsupportedTerm,
            "same operands",
        ),
        (
            "@[inline] def f (a b : BitVec w) : BitVec w × Bool := (a - b, b.ssubOverflow a)",
            Code::UnsupportedTerm,
            "ssubOverflow",
        ),
        // A number that one of the four widths cannot hold.
        (
            "@[inline] def f (a b : BitVec w) : BitVec w := a + 256",
            Code::LiteralOutOfRange,
            "256",
        ),
        (
            "@[inline] def f (a b : BitVec 16) : BitVec 16 := a + 65536",
            Code::LiteralOutOfRange,
            "65536",
        ),
        // Widths and types that do not meet.
        (
            "@[inline] def f (a b : BitVec 12) : BitVec 12 := a",
            Code::UnsupportedType,
            "8, 16, 32 or 64",
        ),
        (
            "@[inline] def f (a b : BitVec w) : BitVec 8 := a",
            Code::TypeMismatch,
            "one width",
        ),
        (
            "@[inline] def f (a b : BitVec 8) : Bool := a = BitVec.intMin 16",
            Code::TypeMismatch,
            "one width",
        ),
        (
            "@[inline] def f (a b : BitVec w) : Bool := a + b",
            Code::TypeMismatch,
            "Bool",
        ),
        // Names.
        (
            "@[inline] def f (a a : BitVec w) : BitVec w := a",
            Code::ShadowedName,
            "`a`",
        ),
        (
            "@[inline] def f (a b : BitVec w) : BitVec w :=\n  let a := b\n  a",
            Code::ShadowedName,
            "`a`",
        ),
        (
            "@[inline] def f (a b : BitVec w) : BitVec w := c",
            Code::UnknownName,
            "`c`",
        ),
        (
            "@[inline] def sdiv (a b : BitVec w) : BitVec w := a",
            Code::ShadowedName,
            "`sdiv`",
        ),
        // A definition must say how it is called.
        (
            "def f (a b : BitVec w) : BitVec w := a",
            Code::UnexpectedToken,
            "@[inline]",
        ),
    ];
    for (definition, code, part) in cases {
        let refusal = generate_llvm("M.lean", &source(definition)).expect_err(definition);
        assert_eq!(refusal.code, code, "{definition}: {refusal}");
        assert!(refusal.message.contains(part), "{definition}: {refusal}");
    }
    let bare = "/-- D. -/\n@[inline] def f (a b : BitVec w) : BitVec w := a\n";
    let refusal = generate_llvm("M.lean", bare).expect_err("no namespace");
    assert_eq!(refusal.code, Code::UnexpectedToken);
    let no_proofs = source("").replace("import llvm_ops\n", "");
    let refusal = generate_llvm("M.lean", &no_proofs).expect_err("no `llvm_ops`");
    assert!(refusal.message.contains("import"), "{refusal}");
}
