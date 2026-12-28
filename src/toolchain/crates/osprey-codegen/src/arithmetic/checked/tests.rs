//! The LLVM IR generated from `checked_math.lean` answers what exact arithmetic answers ([ARITH-CHECKED-MATH]).
//! The theorems are about the Lean definitions, and the generator that writes the IR is not proved. Clang compiles
//! the very text the compiler puts in programs, and `exact.c` compares it with arithmetic in 128 bits.

use super::checked_math as math;
use super::checked_math::Generated;
use crate::testkit::scratch_dir;
use std::collections::BTreeSet;
use std::process::Command;

/// Each generated operation, the C operator it answers for, and whether its words are signed.
const OPERATIONS: &[(&[Generated], char, bool)] = &[
    (math::ADD_SIGNED, '+', true),
    (math::ADD_UNSIGNED, '+', false),
    (math::SUB_SIGNED, '-', true),
    (math::SUB_UNSIGNED, '-', false),
    (math::MUL_SIGNED, '*', true),
    (math::MUL_UNSIGNED, '*', false),
    (math::MUL_SIGNED_BY_PARTS, '*', true),
    (math::MUL_UNSIGNED_BY_PARTS, '*', false),
    (math::DIV_SIGNED, '/', true),
    (math::DIV_UNSIGNED, '/', false),
    (math::REM_SIGNED, '%', true),
    (math::REM_UNSIGNED, '%', false),
];

/// The definition of `function` and all it needs.
fn definitions(function: &'static Generated, into: &mut BTreeSet<&'static str>) {
    let _ = into.insert(function.ir);
    into.extend(function.declares);
    let same = |callee: &&'static Generated| callee.width == function.width;
    for callee in function.calls.iter().flat_map(|w| w.iter()).filter(same) {
        definitions(callee, into);
    }
}

/// `uint32_t name(uint64_t a, uint64_t b, uint64_t *answer)`: the number through the pointer, fault `n` as bit `n`.
fn entry(function: &Generated, name: &str) -> String {
    let (ty, symbol) = (function.result, function.symbol);
    let word = format!("i{}", function.width);
    let resize = |op: &str, from: &str, value: &str, to: &str| match function.width {
        64 => format!("add i64 {value}, 0"),
        _ => format!("{op} {from} {value} to {to}"),
    };
    let second = match ty.matches(", i1").count() {
        2 => format!("extractvalue {ty} %r, 2"),
        _ => "and i1 false, false".to_owned(),
    };
    format!(
        "define i32 @{name}(i64 %a, i64 %b, i64* %answer) {{\n\
         \x20 %x = {}\n  %y = {}\n  %r = call {ty} @{symbol}({word} %x, {word} %y)\n\
         \x20 %n = extractvalue {ty} %r, 0\n  %wide = {}\n  store i64 %wide, i64* %answer\n\
         \x20 %f = extractvalue {ty} %r, 1\n  %g = {second}\n\
         \x20 %low = zext i1 %f to i32\n  %high = select i1 %g, i32 2, i32 0\n\
         \x20 %faults = or i32 %low, %high\n  ret i32 %faults\n}}",
        resize("trunc", "i64", "%a", &word),
        resize("trunc", "i64", "%b", &word),
        resize("zext", &word, "%n", "i64"),
    )
}

/// The IR of every operation at every width, and the lines that name them to `exact.c`.
fn program() -> (String, String) {
    let mut parts = BTreeSet::new();
    let (mut entries, mut table) = (Vec::new(), Vec::new());
    for (widths, operator, signed) in OPERATIONS {
        for function in *widths {
            definitions(function, &mut parts);
            let name = function.symbol.replace('.', "_");
            let width = function.width;
            table.push(format!(
                "OPERATION('{operator}', {signed}, {width}, {name})\n"
            ));
            entries.push(entry(function, &name));
        }
    }
    let ir = parts.into_iter().map(str::to_owned).chain(entries);
    (ir.collect::<Vec<_>>().join("\n"), table.concat())
}

#[cfg(unix)]
#[test]
fn every_generated_operation_agrees_with_exact_arithmetic() -> std::io::Result<()> {
    let dir = scratch_dir("checked_math")?;
    let (ir, table) = program();
    std::fs::write(dir.join("operations.ll"), ir)?;
    std::fs::write(dir.join("operations.h"), table)?;
    std::fs::write(dir.join("exact.c"), include_str!("exact.c"))?;
    // Unoptimized, each definition runs as it was written; optimized, as it ships.
    for level in ["-O0", "-O2"] {
        let built = Command::new("clang")
            .current_dir(&dir)
            .args([level, "-Wno-override-module", "exact.c", "operations.ll"])
            .args(["-o", "exact"])
            .output()?;
        let refused = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "{level}: {refused}");
        let run = Command::new(dir.join("exact")).output()?;
        let told = String::from_utf8_lossy(&run.stdout);
        assert_eq!(told, "42 operations, 0 wrong\n", "{level}");
        assert!(run.status.success(), "{level}");
    }
    std::fs::remove_dir_all(dir)
}
