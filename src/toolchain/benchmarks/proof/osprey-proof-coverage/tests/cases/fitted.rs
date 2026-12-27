//! [PROOF-GUARD-SIGNED] A signer's break belongs to the definition that it
//! changes: what stands around that definition may change, and its own lines not.

use osprey_proof_coverage::fitted::apply;

const CODE: &str = "\
/-- The first. -/
def cap (n : Int64) : Int64 :=
  if n < 0 then 0
  else n

/-- The next. -/
def next (n : Int64) : Int64 := n + 1
";

/// The patch quotes the comment of the next definition too, as `git diff` does.
const PATCH: &str = "\
diff --git a/rules.lean b/rules.lean
--- a/rules.lean
+++ b/rules.lean
@@ -1,6 +1,6 @@
 /-- The first. -/
 def cap (n : Int64) : Int64 :=
-  if n < 0 then 0
+  if n < 9 then 0
   else n
 
 /-- The next. -/
";

fn broken(code: &str) -> Result<String, String> {
    apply(code, PATCH, "rules.cap")
}

#[test]
fn a_break_follows_its_definition() {
    let expected = Ok(CODE.replace("n < 0", "n < 9"));
    assert_eq!(broken(CODE), expected);
    // Its neighbours and every comment change, and it moves.
    let beside = CODE
        .replace("The first", "Another word")
        .replace("The next", "Another word");
    let moved = format!("def before : Int64 := 1\n\n{beside}");
    assert_eq!(broken(&moved), Ok(moved.replace("n < 0", "n < 9")));
}

#[test]
fn a_break_of_another_definition_is_void() {
    for changed in [
        CODE.replace("n < 0", "n <= 0"),
        CODE.replace("else n", "else 1"),
        CODE.replace("cap (n", "top (n"),
    ] {
        let why = Err("its break does not apply to the code as it is".to_owned());
        assert_eq!(broken(&changed), why, "{changed}");
    }
    assert!(apply(CODE, "no patch", "rules.cap").is_err());
}

#[test]
fn a_break_that_fits_two_definitions_takes_the_named_one() {
    let code = "def a (n : Int64) : Int64 :=\n  n + 1\n\ndef b (n : Int64) : Int64 :=\n  n + 1\n";
    let patch = "@@ -5 +5 @@\n-  n + 1\n+  n + 2\n";
    let broken = "def a (n : Int64) : Int64 :=\n  n + 1\n\ndef b (n : Int64) : Int64 :=\n  n + 2\n";
    assert_eq!(apply(code, patch, "m.b"), Ok(broken.to_owned()));
    assert_eq!(
        apply(code, patch, "m.c"),
        Err("its break fits several places".to_owned())
    );
}
