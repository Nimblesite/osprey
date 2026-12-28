//! [ARITH-CHECKED-INLINE-FIRST]
use super::*;

const SOURCE: &str = "fn less(a, b) = a - b\nfn left(a, b) = a % b\n\
     fn main() = print(\"${try less(9, 2) ?: 0}, ${try left(9, 2) ?: 0}\")\n";

fn holds(bytes: &[u8], name: &str) -> bool {
    bytes
        .windows(name.len())
        .any(|part| part == name.as_bytes())
}

/// No checked operation is left to call once the first run is over, and the functions that called one are.
#[test]
fn checked_arithmetic_is_inlined_before_llvm_optimises() {
    let parsed = osprey_syntax::parse_program(SOURCE);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let ir = osprey_codegen::compile_program(&parsed.program).expect("codegen");
    let scratch = toolchain::Scratch::new("less.osp", "inline-first").expect("scratch");
    let (ll, inlined) = (scratch.path.join("less.ll"), scratch.path.join("less.bc"));
    std::fs::write(&ll, &ir).expect("write IR");
    let status = inline_first(&ll, &inlined).status().expect("run clang");
    assert!(status.success(), "{status}");
    let bitcode = std::fs::read(&inlined).expect("read bitcode");
    for operation in ["subSigned", "remSigned"] {
        let name = format!("osp.CheckedMath.{operation}.i64");
        assert!(ir.contains(&format!("call {{ i64, i1 }} @{name}(")), "{ir}");
        assert!(!holds(&bitcode, &name), "{name} is still there");
    }
    assert!(holds(&bitcode, "llvm.ssub.with.overflow.i64"));
    assert!(holds(&bitcode, "less"));
}
