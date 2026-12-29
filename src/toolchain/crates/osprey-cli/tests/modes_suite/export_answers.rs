//! What a host gets back from the exports `export_arithmetic` accepts: linked with
//! a C program, called with every pair of edge values and compared with C's own
//! 128-bit arithmetic [ARITH-EFFECT-DISCHARGE] [IOS-HOST-ABI] [ANDROID-HOST-ABI].

use super::export_arithmetic::{text, Refusal, Source, FLAVORS, OPERATIONS, TARGETS};
use super::repo_root::repo_root;
use std::path::Path;
use std::process::Command;

/// The operations every flavor's program exports with the same C signature.
const RING: usize = 4;

/// Exports only the Default program has: total helpers, several faults in one
/// `try`, a fault inside a called helper, its kind, a string, floats, a byte.
const EXTRAS: &str = r#"
fn increment(n) = try (n + 1) ?: n
fn clamped(a, b) = satAdd(a, b)
fn wrapped(a, b) = wrapAdd(a, b)
fn mixed(a, b, c, f) = try (intDiv(a * b + c, a - b) % c) ?: f
fn sum(xs: List<int>) = foldList(xs, 0, fn(acc, x) => acc + x)
fn sumOf(a, b, c, f) = try sum([a, b, c]) ?: f
fn faultKind(a, b, c) = match try (intDiv(a, b) % c + a) {
    Success { value } => 0
    Error { message: error } => match error.kind {
        Overflow => 1
        DivideByZero => 2
        RemainderByZero => 3
    }
}
fn receipt(a, b) = match try (a * b) {
    Success { value } => "→ ${value}"
    Error { message: error } => "✗ overflow"
}
fn small(a: int8, b: int8, f: int8) = try (a + b) ?: f
fn ratio(a: float, b: float, f) = try (a / b) ?: f
fn floatRest(a: float, b: float, f) = try (a % b) ?: f
"#;

/// A program and the C host's view of it.
struct Hosted<'a> {
    source: Source,
    /// What the C name of each export starts with.
    prefix: &'a str,
    /// The part of the fixture this program answers for.
    part: Option<&'a str>,
    memories: &'a [&'a str],
    /// How many answers the host compares, so a shortened run fails.
    checks: u32,
}

impl Hosted<'_> {
    /// Every target's own IR, under every memory backend, answers exactly.
    fn answers_exactly(&self) -> std::io::Result<()> {
        for memory in self.memories {
            let mut ran: Vec<String> = Vec::new();
            for target in TARGETS {
                let ir = self.source.ir(target, memory)?;
                self.keeps_the_c_signature(&ir);
                // Slices that share their IR share its answers.
                if !ran.contains(&ir) {
                    let expected = format!("{} checks, 0 failed\n", self.checks);
                    assert_eq!(self.report(&ir, memory)?, expected, "{target} {memory}");
                    ran.push(ir);
                }
            }
        }
        Ok(())
    }

    fn keeps_the_c_signature(&self, ir: &str) {
        for op in &OPERATIONS[..RING] {
            let (prefix, name) = (self.prefix, op.name);
            let wrapper = format!("define i64 @{prefix}{name}(i64 %p0, i64 %p1, i64 %p2) {{");
            assert_eq!(ir.matches(&wrapper).count(), 1, "{wrapper}\n{ir}");
        }
    }

    /// Links `ir` with this machine's runtime and the C host, and returns what the
    /// host printed. Only the CPU differs from a phone: the IR is the target's own.
    fn report(&self, ir: &str, memory: &str) -> std::io::Result<String> {
        let module = self.source.directory.join("app.ll");
        let host = self.source.directory.join("host");
        std::fs::write(&module, ir)?;
        let runtime = format!("src/toolchain/compiler/bin/libfiber_runtime_{memory}.a");
        let names = OPERATIONS[..RING]
            .iter()
            .map(|op| format!("-D{}={}{}", op.name.to_uppercase(), self.prefix, op.name));
        let built = Command::new("clang")
            .args(["-O2", "-Wall", "-Wextra", "-Werror", "-Wno-override-module"])
            .args(names.chain(self.part.map(|part| format!("-D{part}"))))
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/export_arithmetic.c"))
            .args([module, repo_root().join(runtime)])
            .args(["-lm", "-lpthread", "-o"])
            .arg(&host)
            .output()?;
        assert!(built.status.success(), "{}", text(&built.stderr));
        let ran = Command::new(host).env("OSPREY_ARC_DEBUG", "1").output()?;
        let left = text(&ran.stderr);
        // Only the counting heap reports what is left when the host exits.
        let clean = match memory {
            "arc" => Some("[osp-arc] exit: 0 live objects, 0 KiB (+0 immortal)"),
            _ => None,
        };
        assert_eq!(left.lines().next(), clean, "{memory}: {left}");
        Ok(text(&ran.stdout))
    }
}

/// 18 x 18 operand pairs with 2 fallbacks and 6 operations, and `osprey_main`.
const CORE_CHECKS: u32 = 18 * 18 * 2 * 6 + 1;
/// Every byte pair, 11 x 11 floats twice, 18 increments, and for each operand
/// pair 2 total helpers, 3 compounds with 18 third operands, and 3 receipts.
const EXTRA_CHECKS: u32 = 256 * 256 + 11 * 11 * 2 + 18 + 18 * 18 * (2 + 3 * 18 + 3);

#[test]
fn handled_exports_answer_exactly_in_every_flavor() -> std::io::Result<()> {
    for flavor in &FLAVORS {
        let default = flavor.extension == "osp";
        let extras = if default { EXTRAS } else { "" };
        let program = flavor.program(flavor.handled) + extras;
        let tag = format!("answers_{}", flavor.extension);
        let hosted = Hosted {
            source: Source::new(&tag, &format!("lib.{}", flavor.extension), &program)?,
            prefix: "osprey_",
            part: default.then_some("EXTRAS"),
            memories: &["arc", "ownership"],
            checks: CORE_CHECKS + if default { EXTRA_CHECKS } else { 0 },
        };
        hosted.answers_exactly()?;
    }
    Ok(())
}

/// A helper C has no type for stays inside the library.
#[test]
fn a_function_without_a_c_type_is_not_exported() -> std::io::Result<()> {
    let program = format!("{EXTRAS}fn checked(a, b) = checkedAdd(a, b)\n");
    let source = Source::new("internal", "app.osp", &program)?;
    for target in TARGETS {
        let ir = source.ir(target, "arc")?;
        for internal in ["sum", "checked"] {
            assert!(
                !ir.contains(&format!("@osprey_{internal}(")),
                "{target}: {internal}"
            );
        }
    }
    Ok(())
}

/// Dart integers wrap, so its `+ - *` exports need no handler and never answer a
/// fallback; `~/` still faults. Its core library has no ownership build.
/// [FLAVOR-DART-ARITH]
#[test]
fn dart_exports_wrap_and_refuse_only_division() -> std::io::Result<()> {
    let line = "int NAME(int a, int b, int f) => EXPR;\n";
    let program: String = OPERATIONS[..RING]
        .iter()
        .map(|op| line.replace("NAME", op.name).replace("EXPR", op.expression))
        .collect();
    let source = Source::new("dart", "lib.dart", &program)?;
    // A lone Dart file is a library named after its folder.
    let folder = source
        .directory
        .file_name()
        .unwrap_or_default()
        .display()
        .to_string();
    let hosted = Hosted {
        source,
        prefix: &format!("osprey_{folder}_"),
        part: Some("WRAPS"),
        memories: &["arc"],
        checks: 18 * 18 * 2 * 4 + 1,
    };
    hosted.answers_exactly()?;

    let divided = "\nint quotient(int a, int b) => a ~/ b;\n";
    std::fs::write(hosted.source.directory.join("lib.dart"), divided)?;
    let name = format!("{folder}::quotient");
    let expected = [Refusal(
        2,
        0,
        &name,
        "`Arith.divideByZero`, `Arith.overflow`",
    )];
    TARGETS
        .iter()
        .try_for_each(|target| hosted.source.refuses(target, &expected))
}
