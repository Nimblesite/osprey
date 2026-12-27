//! [PROOF-COVERAGE-FEATURES] and [PROOF-COVERAGE-ANY-INPUT]: every feature is
//! in the total from the day it exists, and only a theorem for every input
//! moves one out of the unproven part.

use osprey_proof_coverage::features::{report, SCHEMA as SCHEMA_FILE, TIES};
use osprey_proof_coverage::figures::projects;
use osprey_proof_coverage::gates;
use osprey_proof_coverage::report::Report;
use std::path::Path;

use super::common::{fixture, noticed, sign, RUN};

/// A cut of the AST schema with every variant the score leaves out.
pub(crate) const SCHEMA: &str = "# union Expr {
union Expr {
    # Integer { not a variant }
    Integer { _0: Int }
    Binary {
        # Operator token.
        Op: String
    }
    Unary { op: String }
    Default
}
union Stmt {
    Import { _0: Int }
    Namespace { a: Int }
    Type { a: Int }
    Signature { a: Int }
    Expr { a: Int }
    Let { a: Int }
}
union Pattern {
    Wildcard
}
union InterpolatedPart {
    Text { _0: String }
    Expr { _0: Expr }
}
union SelectOperation {
    Send {
        a: Int
    }
}
type Other {
    Never: Int
}
";

const GATE: &str = r#"program="$root/p.osp"
out="$root/target/proof/g"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedP f > "$dir/EmittedP.lean"
translate "$out/emitted.ll" "$out/emitted"
prove_module "$out/emitted" P
"#;

const EMITTED: &str = "define i64 @f() {\n}\ndefine i64 @k() {\n}\ndefine i64 @t() {\n}\n";
const BROKEN: [(&str, &str); 3] = [("f(i64,i1)", "f"), ("k(i64,i1)", "k"), ("t(i64,i1)", "t")];

fn measured(theorem: &str, ties: &str) -> Result<Report, String> {
    let repo = fixture(&[
        (
            "scripts/make/proof.mk",
            "\tbash scripts/proof/g.sh\n\tbash scripts/proof/w.sh\n",
        ),
        ("scripts/proof/g.sh", GATE),
        (
            "scripts/proof/proof-guard/manifest.txt",
            "src/toolchain/benchmarks/proof/tools/P.lean | proves-ir | scripts/proof/g.sh | _t\n",
        ),
        ("src/toolchain/benchmarks/proof/tools/P.lean", theorem),
        (
            "scripts/proof/w.sh",
            &GATE
                .replace("/g\"", "/w\"")
                .replace("arc", "arc --target=wasm32"),
        ),
        ("p.osp", PROGRAM),
        (SCHEMA_FILE, SCHEMA),
        (TIES, ties),
        ("target/proof/g/emitted.ll", EMITTED),
        ("target/proof/w/emitted.ll", EMITTED),
        ("target/proof/breaks/g.txt", &noticed(&BROKEN)),
        ("target/proof/breaks/w.txt", &noticed(&BROKEN)),
    ]);
    sign(&repo, RUN);
    report(&repo, &["print".to_owned()], &gates::load(&repo)?)
}

/// One theorem about each function, with these binders, arguments and answer.
fn about(binders: &str, arguments: &str, answer: &str) -> String {
    let one = |f: &str| {
        format!("theorem {f} {binders} :\n    run EmittedP.«{f}(i64,i1)» {arguments} = {answer} := by rfl\n")
    };
    one("f") + &one("k") + &one("t")
}

/// A program with one function for each form of `||`.
const PROGRAM: &str = "fn f(a, b) = a || b\nfn k(a, b) = a || true\nfn t(a, b) = try (a || b)\n";
const TIE: &str = "|| bool | variables | f(i64,i1) | g\n\
                   || bool | constant | k(i64,i1) | g\n\
                   || bool | wasm32 | f(i64,i1) | w\n";

#[test]
fn every_feature_is_in_the_total_and_only_a_backed_line_proves_one() {
    let every = about(
        "(a : Int) (b : Bool) (h : IsInt a)",
        "[.int a, flag b]",
        ".ok a",
    );
    let report = measured(&every, TIE).expect("the line is backed");
    let names: Vec<&str> = report.functions.iter().map(|f| f.name.as_str()).collect();
    for name in [
        "Expr.Integer",
        "Expr.Default",
        "Stmt.Let",
        "Pattern.Wildcard",
        "SelectOperation.Send",
        "+ int",
        "+ list",
        "% float",
        "!= bool",
        ">= string",
        "|| bool",
        "unary - float",
        "builtin print",
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    for name in [
        "Expr.Binary",
        "Stmt.Import",
        "Expr.Op",
        "Other.Never",
        "< bool",
    ] {
        assert!(!names.contains(&name), "{name} in {names:?}");
    }
    assert_eq!(names.len(), 5 + 8 + 4 + 8 + 12 + 3 + 2 + 1);
    assert_eq!((report.verified_lines, report.total_lines), (1, 43));
    let groups = projects(&[report], &[]).expect("features need no source");
    let counted: Vec<(&str, u64, u64)> = groups
        .iter()
        .map(|g| (g.name.as_str(), g.proven, g.total))
        .collect();
    assert_eq!(
        counted,
        [
            ("constructs", 0, 5),
            ("operators", 1, 37),
            ("builtins", 0, 1)
        ],
        "every feature is in one group"
    );
    let proven: Vec<&String> = groups.iter().flat_map(|g| &g.names).collect();
    assert_eq!(proven, ["|| bool"]);
    let none = measured(&every, "# nothing\n").expect("no line is fine");
    assert_eq!((none.verified_lines, none.total_lines), (0, 43));
}

/// `+`, `-`, `*`, `%` and `intDiv` as they stood: proved inside `try` alone,
/// while `a + b`, `try intDiv(a, 2)` and wasm32's `*` emit something else.
#[test]
fn a_feature_proven_in_only_one_of_its_forms_is_unproven() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    let lines: Vec<&str> = TIE.lines().collect();
    for left_out in 0..lines.len() {
        let kept: String = lines
            .iter()
            .enumerate()
            .filter(|(at, _)| *at != left_out)
            .map(|(_, line)| format!("{line}\n"))
            .collect();
        let report = measured(&every, &kept).expect("each line is backed");
        assert_eq!(
            report.verified_lines,
            0,
            "without {:?}",
            lines.get(left_out)
        );
        assert_eq!(report.total_lines, 43, "it stays in the total");
        let or = report.functions.iter().find(|f| f.name == "|| bool");
        assert_eq!(or.map(|f| f.forms.len()), Some(2), "{or:?}");
    }
    let only_try = measured(&every, "+ int | try variables | t(i64,i1) | g\n");
    assert_eq!(only_try.expect("the line is backed").verified_lines, 0);
    for (tie, why) in [
        (
            "+ int | variables | t(i64,i1) | g\n",
            "t(i64,i1) is not `variables`",
        ),
        (
            "+ int | constant | f(i64,i1) | g\n",
            "f(i64,i1) is not `constant`",
        ),
        (
            "+ int | try constant | k(i64,i1) | g\n",
            "k(i64,i1) is not `try constant`",
        ),
        (
            "+ int | wasm32 | f(i64,i1) | g\n",
            "f(i64,i1) is not `wasm32`",
        ),
        (
            "+ int | variables | f(i64,i1) | w\n",
            "f(i64,i1) is not `variables`",
        ),
        (
            "|| bool | try variables | t(i64,i1) | g\n",
            "|| bool has no form try variables",
        ),
        (
            "Expr.Integer | variables | f(i64,i1) | g\n",
            "Expr.Integer has no form variables",
        ),
        (
            "+ int | variables | f(i64,i1) | g\n+ int | variables | f(i64,i1) | g\n",
            "+ int has no form variables left to prove",
        ),
    ] {
        let refused = measured(&every, tie).expect_err(why);
        assert!(refused.contains(why), "{why}: {refused}");
    }
}

#[test]
fn a_theorem_that_leaves_an_input_out_settles_nothing() {
    let ints = "(a : Int) (b : Bool)";
    for (theorem, why) in [
        (about(ints, "[.int 3, flag b]", ".ok 3"), "a picked number"),
        (about(ints, "[.int a, flag true]", ".ok a"), "a picked flag"),
        (about(ints, "[.int a]", ".ok a"), "a missing argument"),
        (about("(a b : Int)", "[.int a, .int a]", ".ok a"), "one variable twice"),
        (about("(a : Nat) (b : Bool)", "[.int a, flag b]", ".ok a"), "no negative number"),
        (about("(a : Bool) (b : Bool)", "[flag a, flag b]", ".ok 0"), "two values of an integer"),
        (about("(a : Int) (b : Bool) (h : a > 0)", "[.int a, flag b]", ".ok a"), "an assumption"),
        (about(ints, "[.int a, flag b]", ".ok a ∨ a = 0"), "one of two answers"),
        (about(ints, "[.int a, flag b]", ".error f"), "a run that fails"),
        (
            "theorem t (a : Int) (b : Bool) : runFn EmittedP.«f(i64,i1)» [.int a, flag b] = .ok a := rfl\n".to_owned(),
            "a run that this reader does not know",
        ),
        (
            "def t (a : Int) (b : Bool) : run EmittedP.«f(i64,i1)» [.int a, flag b] = .ok a := rfl\n".to_owned(),
            "no theorem",
        ),
    ] {
        let refused = measured(&theorem, TIE).expect_err(why);
        assert!(
            refused.contains("no theorem of g settles f(i64,i1) for every input"),
            "{why}: {refused}"
        );
    }
}

#[test]
fn a_line_that_names_nothing_real_is_refused() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    for (ties, why) in [
        (
            "+ colour | variables | f(i64,i1) | g\n",
            "+ colour is not a language feature",
        ),
        (
            "Expr.Binary | variables | f(i64,i1) | g\n",
            "Expr.Binary is not a language feature",
        ),
        ("+ int | variables | f(i64,i1) | h\n", "there is no gate h"),
        (
            "+ int | variables | f(i64,i64) | g\n",
            "no theorem of g settles f(i64,i64)",
        ),
        (
            "+ int | variables | f(i64,ptr) | g\n",
            "no theorem of g settles f(i64,ptr)",
        ),
        ("+ int | variables | f | g\n", "no theorem of g settles f "),
        ("+ int | g\n", "not `feature | form | function | gate`"),
    ] {
        let refused = measured(&every, ties).expect_err(why);
        assert!(refused.contains(why), "{refused}");
    }
    let empty = fixture(&[(SCHEMA_FILE, "type Expr {\n}\n"), (TIES, "")]);
    let refused = report(Path::new(&empty), &[], &[]).expect_err("an unread schema");
    assert!(refused.contains("has no union Expr"), "{refused}");
    let renamed = SCHEMA.replace("    Import {", "    Bring {");
    let moved = fixture(&[(SCHEMA_FILE, &renamed), (TIES, "")]);
    let refused = report(Path::new(&moved), &[], &[]).expect_err("a stale exclusion");
    assert!(refused.contains("has no Stmt.Import"), "{refused}");
}
