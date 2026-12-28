//! [PROOF-COVERAGE-USELESS] A definition is also made useless: it always gives one answer, or hands a parameter back. A theorem that
//! only limits the answer is true of those, so it proves nothing on its own.

use super::common::{fixture, run, MEASURE};

const CLAMP: &str = "namespace clamp
structure Span where
  start : Int64
  held : Bool
def clamp (x limit : Int64) : Int64 :=
  if x < 0 then 0 else min x limit
def add (a b : Int64) : Int64 × Bool :=
  (a + b, a < 0)
def both (a b : Bool) : Bool :=
  a && b
def limit : Int64 := 10
def ten (a : Int64) : Int64 :=
  10
def same (a : Int64) : Int64 :=
  a
def opened (span : Span) : Span :=
  { span with held := true }
def fresh (start : Int64) : Span :=
  { start := start, held := limit < 3 }
end clamp
";

#[test]
fn every_definition_that_reads_its_input_is_made_useless() {
    let repo = fixture(&[
        ("clamp.lean", CLAMP),
        ("scripts/proof/compiled-proofs.txt", ""),
        (
            "scripts/proof/proof-guard/manifest.txt",
            "clamp.lean | source | clamp.rs |\n",
        ),
    ]);
    let source = repo.join("clamp.lean").to_string_lossy().into_owned();
    let out = repo.join("broken");
    let made = run(MEASURE, &repo, &["breaks", &source, &out.to_string_lossy()]);
    let said = String::from_utf8_lossy(&made.stderr).into_owned();
    assert!(made.status.success(), "{said}");
    let useless = |definition: &str| {
        let folders = std::fs::read_dir(out.join(definition)).expect("the breaks of a definition");
        let mut found: Vec<(String, String)> = folders
            .map(|folder| folder.expect("a folder").path())
            .map(|path| {
                let name = path
                    .file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned();
                let text = std::fs::read_to_string(path.join("clamp.lean")).expect("a broken copy");
                let after = text.split("    )\n").nth(1).unwrap_or_default();
                let change = after.lines().next().unwrap_or_default();
                (name, change.trim().to_owned())
            })
            .filter(|(name, _)| name.starts_with("always") || name.starts_with("same-as"))
            .collect();
        found.sort();
        found
    };
    let pairs = |all: &[(&str, &str)]| -> Vec<(String, String)> {
        let owned = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
        all.iter().map(owned).collect()
    };
    let expected: [(&str, &[(&str, &str)]); 8] = [
        (
            "clamp",
            &[
                ("always-0", "0"),
                ("always-2147483647", "2147483647"),
                ("same-as-limit", "limit"),
                ("same-as-x", "x"),
            ],
        ),
        (
            "add",
            &[
                ("always-0", "(0, whole.2)"),
                (
                    "always-0-false",
                    "if whole.1 == 0 then whole else (0, false)",
                ),
                ("always-0-true", "if whole.1 == 0 then whole else (0, true)"),
                ("always-2147483647", "(2147483647, whole.2)"),
                ("always-false-2", "(whole.1, false)"),
                ("always-true-2", "(whole.1, true)"),
            ],
        ),
        (
            "both",
            &[
                ("always-false", "false"),
                ("always-true", "true"),
                ("same-as-a", "a"),
                ("same-as-b", "b"),
            ],
        ),
        ("limit", &[]),
        ("ten", &[]),
        (
            "same",
            &[("always-0", "0"), ("always-2147483647", "2147483647")],
        ),
        (
            "opened",
            &[
                ("always-0-start", "{ whole with start := 0 }"),
                (
                    "always-2147483647-start",
                    "{ whole with start := 2147483647 }",
                ),
                ("same-as-span", "span"),
            ],
        ),
        (
            "fresh",
            &[
                ("always-0-start", "{ whole with start := 0 }"),
                (
                    "always-2147483647-start",
                    "{ whole with start := 2147483647 }",
                ),
            ],
        ),
    ];
    for (definition, wanted) in expected {
        assert_eq!(useless(definition), pairs(wanted), "{definition}");
    }
    let copy =
        |at: &str| std::fs::read_to_string(out.join(at).join("clamp.lean")).expect("a broken copy");
    // A parameter that makes no difference any more, and one that never did has no such copy.
    let deaf = copy("both/ignores-b-true");
    assert!(
        deaf.contains("def both (a b : Bool) : Bool :=\n  let b : Bool := true\n  a && b\n"),
        "{deaf}"
    );
    assert!(copy("clamp/ignores-limit-0").contains("let limit : Int64 := 0\n  if x < 0"));
    assert!(!out.join("ten/ignores-a-0").exists());
    // Several at once: each in the same way, or each in the way that lets nothing happen.
    let zero = copy("together/always-0");
    assert_eq!(zero.matches("  0\n").count(), 2, "{zero}");
    assert!(
        zero.contains("(0, whole.2)") && zero.contains("  a && b\n"),
        "{zero}"
    );
    let idle = copy("together/idle");
    for change in [
        "\n  x\n",
        "(whole.1, false)",
        "\n  false\n",
        "\n  0\n",
        "\n  span\n",
        "{ whole with start := 0 }",
    ] {
        assert!(idle.contains(change), "{change} in {idle}");
    }
    let busy = copy("together/busy");
    for change in [
        "\n  x\n",
        "(whole.1, true)",
        "\n  true\n",
        "\n  2147483647\n",
    ] {
        assert!(busy.contains(change), "{change} in {busy}");
    }
}
