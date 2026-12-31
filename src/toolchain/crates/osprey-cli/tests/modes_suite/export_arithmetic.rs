//! Arithmetic at the C boundary of an app library [ARITH-EFFECT-DISCHARGE]
//! [IOS-HOST-ABI] [ANDROID-HOST-ABI]. The host picks the operands and installs no
//! handler, so an export either answers every fault itself or is refused where it
//! was written. `export_answers` calls the accepted programs from C.

use super::testkit::scratch_dir;
use super::text;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Every target that publishes the mobile C boundary.
pub(super) const TARGETS: [&str; 5] = ["android-arm64", "android-x64", "ios", "ios-sim", "macos"];

/// One operation on the host's operands, spelled the same in every flavor.
pub(super) struct Operation {
    pub(super) name: &'static str,
    pub(super) expression: &'static str,
    faults: &'static str,
}

const fn operation(
    name: &'static str,
    expression: &'static str,
    faults: &'static str,
) -> Operation {
    Operation {
        name,
        expression,
        faults,
    }
}

const OVERFLOW: &str = "`Arith.overflow`";
pub(super) const OPERATIONS: [Operation; 6] = [
    operation("add", "a + b", OVERFLOW),
    operation("sub", "a - b", OVERFLOW),
    operation("mul", "a * b", OVERFLOW),
    operation("negated", "-a", OVERFLOW),
    operation(
        "quotient",
        "intDiv(a, b)",
        "`Arith.divideByZero`, `Arith.overflow`",
    ),
    operation("rest", "a % b", "`Arith.remainderByZero`"),
];

/// How a flavor writes an export that leaves its faults to the caller, and one
/// that answers `f` for them. `NAME` and `EXPR` stand for the operation's own.
pub(super) struct Flavor {
    pub(super) extension: &'static str,
    unhandled: &'static str,
    pub(super) handled: &'static str,
    column: u32,
}

pub(super) const FLAVORS: [Flavor; 4] = [
    Flavor {
        extension: "osp",
        unhandled: "fn NAME(a: int, b: int, f: int) = EXPR",
        handled: "fn NAME(a: int, b: int, f: int) = try (EXPR) ?: f",
        column: 3,
    },
    Flavor {
        extension: "ospml",
        unhandled: "NAME (a : int, b : int, f : int) = EXPR",
        handled: "NAME (a : int, b : int, f : int) = try (EXPR) ?: f",
        column: 0,
    },
    Flavor {
        extension: "py",
        unhandled: "def NAME(a: int, b: int, f: int): return EXPR",
        handled: "def NAME(a: int, b: int, f: int): return unwrap_or(attempt(lambda: EXPR), f)",
        column: 0,
    },
    Flavor {
        extension: "ts",
        unhandled: "function NAME(a: int, b: int, f: int) { return EXPR; }",
        handled:
            "function NAME(a: int, b: int, f: int) { return unwrapOr(attempt(() => EXPR), f); }",
        column: 0,
    },
];

impl Flavor {
    /// Line 1 names the flavor for the extensions Osprey does not own.
    pub(super) fn program(&self, template: &str) -> String {
        let header = match self.extension {
            "py" => "# osprey: flavor=python",
            "ts" => "// osprey: flavor=typescript",
            "ospml" => "(* exports *)",
            _ => "// exports",
        };
        OPERATIONS.iter().fold(header.to_owned(), |program, op| {
            let line = template
                .replace("NAME", op.name)
                .replace("EXPR", op.expression);
            format!("{program}\n{line}")
        }) + "\n"
    }
}

pub(super) struct Source {
    pub(super) directory: PathBuf,
    file: PathBuf,
}

impl Source {
    pub(super) fn new(tag: &str, name: &str, text: &str) -> std::io::Result<Self> {
        let directory = scratch_dir(&format!("export_arithmetic_{tag}"))?.canonicalize()?;
        let file = directory.join(name);
        std::fs::write(&file, text)?;
        Ok(Self { directory, file })
    }

    fn compile(&self, target: &str, arguments: &[&str]) -> std::io::Result<Output> {
        Command::new(env!("CARGO_BIN_EXE_osprey"))
            .args([self.file.as_os_str(), "--no-warnings".as_ref()])
            .arg(format!("--target={target}"))
            .args(arguments)
            .output()
    }

    /// The IR for `target`; the compiler must accept the program and say nothing.
    pub(super) fn ir(&self, target: &str, memory: &str) -> std::io::Result<String> {
        let output = self.compile(target, &["--llvm", &format!("--memory={memory}")])?;
        assert_eq!(text(&output.stderr), "", "{target} {memory}");
        assert!(output.status.success(), "{target} {memory}");
        Ok(text(&output.stdout))
    }

    /// The compiler must refuse the program for exactly `expected`, whichever
    /// way it is asked, and leave no IR and no archive.
    pub(super) fn refuses(&self, target: &str, expected: &[Refusal<'_>]) -> std::io::Result<()> {
        let archive = self.directory.join("app.a");
        let out = archive.display().to_string();
        let lines: Vec<_> = expected
            .iter()
            .map(|r| r.line(&self.file, target))
            .collect();
        for mode in [&["--check"][..], &["--llvm"], &["--compile", "-o", &out]] {
            let output = self.compile(target, mode)?;
            assert_eq!(text(&output.stderr), lines.concat(), "{target} {mode:?}");
            assert_eq!(output.status.code(), Some(1), "{target} {mode:?}");
            assert_eq!(text(&output.stdout), "", "{target} {mode:?}");
            assert!(
                !archive.exists(),
                "{target}: a refused program was archived"
            );
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.directory));
    }
}

/// One export the compiler must refuse: where it is, its name and its faults.
pub(super) struct Refusal<'a>(
    pub(super) u32,
    pub(super) u32,
    pub(super) &'a str,
    pub(super) &'a str,
);

impl Refusal<'_> {
    fn line(&self, file: &Path, target: &str) -> String {
        let Self(line, column, name, faults) = self;
        format!(
            "{}:{line}:{column}: target `{target}` C ABI: Nothing handles {faults} at library export `{name}`. Wrap the arithmetic in `try` (or `attempt(() => ...)`) and handle the `Result`.\n",
            file.display()
        )
    }
}

/// Every operation, in every flavor that raises: each export is reported once,
/// at its own line, in source order.
#[test]
fn every_unhandled_operation_is_refused_at_its_line() -> std::io::Result<()> {
    for flavor in &FLAVORS {
        let name = format!("lib.{}", flavor.extension);
        let source = Source::new(
            &format!("refused_{}", flavor.extension),
            &name,
            &flavor.program(flavor.unhandled),
        )?;
        let expected: Vec<_> = (2..)
            .zip(&OPERATIONS)
            .map(|(line, op)| Refusal(line, flavor.column, op.name, op.faults))
            .collect();
        for target in TARGETS {
            source.refuses(target, &expected)?;
        }
    }
    Ok(())
}

const SCENARIO: &str = "fn increment(n) = n + 1\n\
                        fn sum(xs: List<int>) = foldList(xs, 0, fn(acc, x) => acc + x)\n\
                        fn handled(a, b) = try sum([a, b]) ?: 0\n\
                        \n\
                        fn viaHelper(a, b) = sum([a, b])\n\
                        fn mixed(a, b) = intDiv(a * b, a - b) % b\n\
                        fn small(a: int8, b: int8) = a + b\n\
                        fn ratio(a: float, b: float) = a / b\n\
                        fn floatRest(a: float, b: float) = a % b\n\
                        fn partly(a, b) = (try (a + b) ?: 0) * b\n\
                        fn total(a, b) = satAdd(wrapMul(a, b), 1)\n";
const EVERY_FAULT: &str = "`Arith.divideByZero`, `Arith.overflow`, `Arith.remainderByZero`";
const REFUSED_IN_SCENARIO: [Refusal<'_>; 7] = [
    Refusal(1, 3, "increment", OVERFLOW),
    Refusal(5, 3, "viaHelper", OVERFLOW),
    Refusal(6, 3, "mixed", EVERY_FAULT),
    Refusal(7, 3, "small", OVERFLOW),
    Refusal(8, 3, "ratio", "`Arith.divideByZero`"),
    Refusal(9, 3, "floatRest", "`Arith.remainderByZero`"),
    Refusal(10, 3, "partly", OVERFLOW),
];

/// The case the first Android test named: the host supplies `n`, so `n + 1` is
/// refused, and `sum`, which C cannot call, is reported at the export that calls it.
#[test]
fn scalar_exports_require_handled_overflow() -> std::io::Result<()> {
    let source = Source::new("scenario", "app.osp", SCENARIO)?;
    for target in TARGETS {
        source.refuses(target, &REFUSED_IN_SCENARIO)?;
        // `--entry-only` publishes no function, so nothing is left to the host.
        let entry = source.compile(target, &["--llvm", "--entry-only"])?;
        assert_eq!(text(&entry.stderr), "", "{target}");
        assert!(entry.status.success(), "{target}");
        let ir = text(&entry.stdout);
        assert!(!ir.contains("@osprey_increment("), "{target}");
    }
    Ok(())
}

const PROJECT: &str = "[project]\nname = \"app\"\nsource_roots = [\".\"]\ndefault_namespace = \"app\"\nentry = \"main.osp\"\n";

/// A project whose entry file holds `entry`, and that file. Its helper file is written beside it.
fn project(tag: &str, entry: &str) -> std::io::Result<(Source, PathBuf)> {
    let mut source = Source::new(tag, "osprey.toml", PROJECT)?;
    let helper = "\n\nfn internal(a: int, b: int) = a * b\n";
    std::fs::write(source.directory.join("a_helper.osp"), helper)?;
    let main = source.directory.join("main.osp");
    std::fs::write(&main, entry)?;
    source.file.clone_from(&source.directory);
    Ok((source, main))
}

/// A project's refusal names the file the export is written in, at that file's
/// own line; a function in another file is internal and is not refused.
#[test]
fn a_project_refusal_names_the_entry_file() -> std::io::Result<()> {
    let entry = "\n\n\nfn area(a: int, b: int) = internal(a, b)\n";
    let (source, main) = project("project", entry)?;
    let expected = Refusal(4, 3, "app::area", OVERFLOW).line(&main, "android-arm64");
    let refused = source.compile("android-arm64", &["--llvm"])?;
    assert_eq!(text(&refused.stderr), expected);
    assert_eq!(text(&refused.stdout), "");
    a_project_exports_only_its_entry_file()
}

fn a_project_exports_only_its_entry_file() -> std::io::Result<()> {
    let entry = "\n\nfn area(a: int, b: int) = try internal(a, b) ?: 0\n";
    let (source, _) = project("project_handled", entry)?;
    let ir = source.ir("android-arm64", "arc")?;
    let exported = "define i64 @osprey_app_area(i64 %p0, i64 %p1)";
    assert!(ir.contains(exported), "{ir}");
    assert!(!ir.contains("@osprey_app_internal("), "{ir}");
    Ok(())
}

/// Only a declared function that C has types for is an export. A name bound to a
/// lambda is a value, so its faults are its callers', and a helper that takes a list
/// or returns a `Result` stays inside the library.
#[test]
fn a_lambda_and_a_function_c_cannot_type_are_not_exports() -> std::io::Result<()> {
    for (name, program) in [
        ("lib.osp", "let add = fn(a: int, b: int) => a + b\nfn sum(xs: List<int>) = foldList(xs, 0, fn(acc, x) => acc + x)\nfn checked(a, b) = checkedAdd(a, b)\nfn kept(a: int) = a\n"),
        ("lib.ts", "// osprey: flavor=typescript\nconst add = (a: int, b: int) => a + b;\nfunction kept(a: int) { return a; }\n"),
    ] {
        let source = Source::new(&format!("internal_{}", name.replace('.', "_")), name, program)?;
        for target in TARGETS {
            let ir = source.ir(target, "arc")?;
            for internal in ["add", "sum", "checked"] {
                assert!(!ir.contains(&format!("@osprey_{internal}(")), "{name} {target}: {ir}");
            }
            assert!(ir.contains("define i64 @osprey_kept(i64 %p0) {"), "{name} {target}: {ir}");
        }
    }
    Ok(())
}
