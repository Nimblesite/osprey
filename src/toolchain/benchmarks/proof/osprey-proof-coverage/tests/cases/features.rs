// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-COVERAGE-FEATURES] and [PROOF-COVERAGE-ANY-INPUT]: every feature is
//! in the total from the day it exists, and only a theorem for every input
//! moves one out of the unproven part.

use osprey_proof_coverage::features::{report, SCHEMA as SCHEMA_FILE, TIES};
use osprey_proof_coverage::figures::projects;
use osprey_proof_coverage::gates;
use osprey_proof_coverage::report::Report;
use std::path::{Path, PathBuf};

use super::common::{fixture, found_out, noticed, sign, RUN};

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

const TABLE: &str = "g | EmittedP | p.osp arc | f | P\nw | EmittedP | p.osp arc wasm32 | f | P\n";

/// The IR that holds each of [`FUNCTIONS`].
fn emitted() -> String {
    let one = |f: &str| format!("define i64 @{f}(i64 %a, i1 %b) {{\n  ret i64 %a\n}}\n");
    FUNCTIONS.map(one).concat()
}

/// The functions that a program of these tests can have.
const FUNCTIONS: [&str; 10] = ["f", "k", "t", "n", "l", "m", "yy", "yn", "ny", "nn"];

fn measured(theorem: &str, ties: &str) -> Result<Report, String> {
    measured_in(PROGRAM, theorem, ties)
}

fn measured_in(program: &str, theorem: &str, ties: &str) -> Result<Report, String> {
    let repo = tied(program, theorem, ties);
    sign(&repo, RUN);
    reported(&repo)
}

fn reported(repo: &Path) -> Result<Report, String> {
    report(
        repo,
        &["print".to_owned(), "intDiv".to_owned()],
        &gates::load(repo)?,
    )
}

/// A repository with one proof file, and nobody has signed it.
fn tied(program: &str, theorem: &str, ties: &str) -> PathBuf {
    // Every theorem that the guard answered for takes two signatures, so only the tied ones have an answer.
    let answered: Vec<&str> = FUNCTIONS
        .into_iter()
        .filter(|f| ties.contains(&format!("| {f}(")))
        .collect();
    let broken: Vec<(&str, &str)> = answered.iter().map(|f| (*f, *f)).collect();
    let answers: String = answered
        .iter()
        .flat_map(|f| ["about\t", f, "\tEmittedP.", f, "\n"])
        .collect();
    fixture(&[
        ("scripts/proof/compiled-proofs.txt", TABLE),
        (
            "scripts/proof/proof-guard/manifest.txt",
            "src/toolchain/benchmarks/proof/tools/P.lean | proof | scripts/proof/g.sh | _t\n",
        ),
        ("src/toolchain/benchmarks/proof/tools/P.lean", theorem),
        ("p.osp", program),
        (SCHEMA_FILE, SCHEMA),
        (TIES, ties),
        ("target/proof/answers/P.answer", &answers),
        (
            "target/proof/compiled/g/emitted/EmittedP.lean",
            "namespace EmittedP\n",
        ),
        (
            "target/proof/compiled/w/emitted/EmittedP.lean",
            "namespace EmittedP\n",
        ),
        ("target/proof/compiled/g/shipped.ll", &emitted()),
        ("target/proof/compiled/w/shipped.ll", &emitted()),
        ("target/proof/breaks/g.txt", &noticed(&broken)),
        ("target/proof/breaks/w.txt", &noticed(&broken)),
    ])
}

/// [PROOF-GUARD-SIGNED] Nobody vouches for the proof, so its form is unproven and the rest is measured.
#[test]
fn a_form_whose_proof_nobody_signed_is_unproven_and_no_error() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    let named = TIE.split(" |").next().expect("a feature");
    let of = |report: Report| {
        let found = report.functions.into_iter().find(|f| f.name == named);
        found.expect("the tied feature")
    };
    let signed = of(measured(&every, TIE).expect("signed"));
    assert!(!signed.forms.is_empty(), "{signed:?}");
    let repo = tied(PROGRAM, "theorem t : 1 = 1 := rfl\n", TIE);
    found_out(&repo, RUN);
    let feature = of(reported(&repo).expect("unsigned is no error"));
    assert!(feature.forms.is_empty(), "{feature:?}");
    assert!(feature.proofs.is_empty(), "{feature:?}");
    let unsigned = |w: &String| w.contains("two agents have not signed it");
    assert!(feature.because.iter().any(unsigned), "{feature:?}");
}

/// One theorem about each function, with these binders, arguments and answer.
fn about(binders: &str, arguments: &str, answer: &str) -> String {
    let one = |f: &str| {
        format!("theorem {f} {binders} :\n    run EmittedP.«{f}(i64,i1)» {arguments} = {answer} := by rfl\n")
    };
    FUNCTIONS.map(one).concat()
}

/// A program with one function for each form of `||`.
const PROGRAM: &str = "fn f(a, b) = a || b
fn k(a, b) = a || true
fn t(a, b) = try (a || b)
fn n(a, b) = a || false
fn l(a, b) = true || a
fn m(a, b) = false || a
fn yy(a, b) = true || true
fn yn(a, b) = true || false
fn ny(a, b) = false || true
fn nn(a, b) = false || false
";
/// The same for `+` of `int`, which has forms inside `try` as well.
const SUMS: &str =
    "fn f(a, b) = a + b\nfn k(a, b) = a + 7\nfn t(a, b) = try (a + b)\nfn n(a, b) = try (a + 7)\nfn yy(a, b) = 3 + 7\n";
const TIE: &str = "|| bool | variables | f(i64,i1) | g
|| bool | true on the right | k(i64,i1) | g
|| bool | false on the right | n(i64,i1) | g
|| bool | true on the left | l(i64,i1) | g
|| bool | false on the left | m(i64,i1) | g
|| bool | true and true | yy(i64,i1) | g
|| bool | true and false | yn(i64,i1) | g
|| bool | false and true | ny(i64,i1) | g
|| bool | false and false | nn(i64,i1) | g
|| bool | wasm32 variables | f(i64,i1) | w
|| bool | wasm32 true on the right | k(i64,i1) | w
|| bool | wasm32 false on the right | n(i64,i1) | w
|| bool | wasm32 true on the left | l(i64,i1) | w
|| bool | wasm32 false on the left | m(i64,i1) | w
|| bool | wasm32 true and true | yy(i64,i1) | w
|| bool | wasm32 true and false | yn(i64,i1) | w
|| bool | wasm32 false and true | ny(i64,i1) | w
|| bool | wasm32 false and false | nn(i64,i1) | w
";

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
    assert_eq!(names.len(), 5 + 8 + 4 + 8 + 12 + 3 + 2 + 2 + 12 * 8);
    assert_eq!((report.verified_lines, report.total_lines), (1, 140));
    let groups = projects(&[report], &[]).expect("features need no source");
    let counted: Vec<(&str, u64, u64)> = groups
        .iter()
        .map(|g| (g.name.as_str(), g.proven, g.total))
        .collect();
    assert_eq!(
        counted,
        [
            ("constructs", 0, 5),
            ("operators", 1, 133),
            ("builtins", 0, 2)
        ],
        "every feature is in one group"
    );
    let proven: Vec<&String> = groups.iter().flat_map(|g| &g.names).collect();
    assert_eq!(proven, ["|| bool"]);
    let none = measured(&every, "# nothing\n").expect("no line is fine");
    assert_eq!((none.verified_lines, none.total_lines), (0, 140));
}

/// `+`, `-`, `*`, `%` and `intDiv` as they stood: proved inside `try` alone,
/// while `a + b`, `try intDiv(a, 2)` and wasm32's `*` emit something else.
#[test]
fn a_feature_proven_in_only_one_of_its_forms_is_unproven() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    let lines: Vec<&str> = TIE.lines().collect();
    let without = |left_out: usize| {
        let others = lines.iter().enumerate().filter(|(at, _)| *at != left_out);
        let kept: String = others.flat_map(|(_, line)| [line, "\n"]).collect();
        let report = measured(&every, &kept).expect("each line is backed");
        let gone = lines.get(left_out);
        assert_eq!(report.verified_lines, 0, "without {gone:?}");
        assert_eq!(report.total_lines, 140, "it stays in the total");
        let or = report.functions.iter().find(|f| f.name == "|| bool");
        assert_eq!(or.map(|f| f.forms.len()), Some(17), "{or:?}");
    };
    let without = &without;
    std::thread::scope(|all| {
        for part in 0..4 {
            let _joined_at_the_end = all.spawn(move || (part..18).step_by(4).for_each(without));
        }
    });
    assert_eq!(lines.len(), 18);
    let only_try = measured_in(SUMS, &every, "+ int | try variables | t(i64,i1) | g\n");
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
            "+ int | wasm32 variables | f(i64,i1) | g\n",
            "f(i64,i1) is not `wasm32 variables`",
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
        let refused = measured_in(SUMS, &every, tie).expect_err(why);
        assert!(refused.contains(why), "{why}: {refused}");
    }
}

/// `x < 42` is one program of 2^64. A theorem about it settles no other constant, natively or on wasm32.
#[test]
fn a_function_with_one_constant_is_never_every_constant() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    for (tie, name) in [
        ("+ int | constant | k(i64,i1) | g\n", "k"),
        ("+ int | try constant | n(i64,i1) | g\n", "n"),
        ("+ int | wasm32 constant | k(i64,i1) | w\n", "k"),
        ("+ int | wasm32 try constant | n(i64,i1) | w\n", "n"),
    ] {
        let refused = measured_in(SUMS, &every, tie).expect_err(tie);
        let why = format!("{name} holds one constant, 7, and `constant` is every one");
        assert!(refused.contains(&why), "{tie}: {refused}");
    }
    let pair = measured_in(SUMS, &every, "+ int | two constants | yy(i64,i1) | g\n")
        .expect_err("one pair");
    assert!(
        pair.contains("yy holds one pair of constants, 3 and 7, and `two constants` is every one"),
        "{pair}"
    );
    for tie in [
        "+ int | constant | yy(i64,i1) | g\n",
        "+ int | two constants | k(i64,i1) | g\n",
    ] {
        let refused = measured_in(SUMS, &every, tie).expect_err(tie);
        assert!(refused.contains("(i64,i1) is not `"), "{tie}: {refused}");
    }
    for (tie, why) in [
        (
            "|| bool | true and false | ny(i64,i1) | g\n",
            "ny(i64,i1) is not `true and false`",
        ),
        (
            "|| bool | true and true | k(i64,i1) | g\n",
            "k(i64,i1) is not `true and true`",
        ),
        (
            "|| bool | true on the left | yy(i64,i1) | g\n",
            "yy(i64,i1) is not `true on the left`",
        ),
        (
            "|| bool | two constants | yy(i64,i1) | g\n",
            "has no form two constants",
        ),
        (
            "|| bool | constant | k(i64,i1) | g\n",
            "has no form constant",
        ),
        (
            "|| bool | constant true | k(i64,i1) | g\n",
            "has no form constant true",
        ),
        (
            "|| bool | false on the right | k(i64,i1) | g\n",
            "k(i64,i1) is not `false on the right`",
        ),
        (
            "|| bool | true on the left | k(i64,i1) | g\n",
            "k(i64,i1) is not `true on the left`",
        ),
        (
            "|| bool | true on the right | l(i64,i1) | g\n",
            "l(i64,i1) is not `true on the right`",
        ),
        (
            "|| bool | true on the right | f(i64,i1) | g\n",
            "f(i64,i1) is not `true on the right`",
        ),
        (
            "|| bool | true on the right | k(i64,i1) | w\n",
            "k(i64,i1) is not `true on the right`",
        ),
        (
            "|| bool | wasm32 true on the right | k(i64,i1) | g\n",
            "is not `wasm32 true on the right`",
        ),
        ("|| bool | wasm32 | f(i64,i1) | w\n", "has no form wasm32"),
    ] {
        let refused = measured(&every, tie).expect_err(why);
        assert!(refused.contains(why), "{why}: {refused}");
    }
}

/// The variables alone, proven natively and on wasm32, leave the constants of both out.
#[test]
fn an_int_operator_without_its_constants_is_unproven() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    let program = "fn f(a, b) = a < b\n";
    let ties = "< int | variables | f(i64,i1) | g\n< int | wasm32 variables | f(i64,i1) | w\n";
    let report = measured_in(program, &every, ties).expect("both lines are backed");
    let less = report
        .functions
        .iter()
        .find(|f| f.name == "< int")
        .expect("a feature");
    assert_eq!(less.forms, ["variables", "wasm32 variables"]);
    assert!(less.proofs.is_empty(), "{less:?}");
    assert_eq!(report.verified_lines, 0);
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

/// A line that names another operator than its function uses, or one of several,
/// would count what nobody proved.
#[test]
fn a_function_is_tied_to_the_one_thing_it_uses() {
    let every = about("(a : Int) (b : Bool)", "[.int a, flag b]", ".ok a");
    for (feature, body) in [
        ("+ int", "a - b"),
        ("+ int", "a + b + a"),
        ("+ int", "a + b * a"),
        ("+ int", "a"),
        ("+ int", "size(a) + b"),
        ("+ int", "intDiv(a, b)"),
        ("< int", "a <= b"),
        ("== int", "a != b"),
        ("! bool", "a != b"),
        ("|| bool", "a && b"),
        ("builtin intDiv", "a % b"),
        ("builtin intDiv", "intDiv(a + b, b)"),
        ("builtin intDiv", "intDiv(size(a), b)"),
        ("builtin intDiv", "size(a)"),
    ] {
        let program = format!("fn f(a, b) = {body}\n");
        for form in ["variables", "wasm32 variables"] {
            let gate = if form.starts_with("wasm32") { "w" } else { "g" };
            let tie = format!("{feature} | {form} | f(i64,i1) | {gate}\n");
            let refused = measured_in(&program, &every, &tie).expect_err(body);
            let why = format!("f is not `{feature}` alone");
            assert!(refused.contains(&why), "{body}: {refused}");
        }
    }
    for (feature, body) in [
        ("+ int", "a + b"),
        ("< int", "(a < b)"),
        ("! bool", "!a"),
        ("builtin intDiv", "intDiv(a, b)"),
    ] {
        let tie = format!("{feature} | variables | f(i64,i1) | g\n");
        let program = format!("fn f(a, b) = {body}\n");
        assert!(measured_in(&program, &every, &tie).is_ok(), "{body}");
    }
}
