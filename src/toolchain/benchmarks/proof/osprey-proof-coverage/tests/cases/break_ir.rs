//! [PROOF-COVERAGE-BROKEN] What each break of compiled code does to it.

use osprey_proof_coverage::break_ir::of;

const IR: &str = "define dso_local range(i32 0, 2) i32 @rule(ptr noundef %0, i1 %1, i64 noundef %2) local_unnamed_addr #0 {
  %4 = icmp eq i64 %2, 9
  br i1 %4, label %5, label %6

5:
  store i32 1, ptr %0, align 4
  tail call void @llvm.lifetime.start.p0(i64 4, ptr %0)
  tail call void @llvm.memset.p0.i64(ptr %0, i8 0, i64 4, i1 false)
  ret i32 7

6:
  ret i32 %4
}

define i8* @link(i8* %a) {
  ret i8* %a
}

define i1 @flag(i1 %a) {
  ret i1 %a
}

define double @half(double %a) {
  ret double %a
}

define i64 @sum(i64 noundef %a, i64 noundef %b) {
  %c = add i64 %a, %b
  ret i64 %c
}

define range(i64 0, 1) i64 @zero() {
  ret i64 0
}

define i64 @same(i64 %a) {
  ret i64 %a
}

define void @fill(ptr %to, i1 %n, i64 %n.wide) {
  %some = select i1 %n, i64 %n.wide, i64 0
  store i64 %some, ptr %to
  ret void
}

define ptr @home(ptr %a) {
  %b = getelementptr i8, ptr %a, i64 8
  ret ptr %b
}

define void @nothing() {
  ret void
}
";

fn names(function: &str) -> Vec<String> {
    let breaks = of(IR, function).unwrap_or_default();
    breaks.into_iter().map(|b| b.name).collect()
}

fn text(function: &str, name: &str) -> String {
    let breaks = of(IR, function).unwrap_or_default();
    let mut its = breaks.into_iter().filter(|b| b.name == name);
    its.next().map_or_else(String::new, |b| b.text)
}

#[test]
fn every_answer_and_every_effect_of_a_function_is_broken() {
    assert_eq!(
        names("rule"),
        [
            "everywhere",
            "at-5",
            "at-23456",
            "at-1",
            "always-0",
            "always-2147483647",
            "ignores-2-0",
            "ignores-2-2147483647",
            "without-1",
            "without-2"
        ]
    );
    let everywhere = text("rule", "everywhere");
    assert!(
        everywhere.starts_with("define dso_local i32 @rule("),
        "{everywhere}"
    );
    for line in [
        "  %osprey.other.8 = xor i32 7, 1\n  ret i32 %osprey.other.8\n",
        "  %osprey.other.11 = xor i32 %4, 1\n  ret i32 %osprey.other.11\n",
    ] {
        assert!(everywhere.contains(line), "{line} in {everywhere}");
    }
    let at = text("rule", "at-23456");
    assert!(
        at.contains("  %osprey.only.8 = icmp eq i64 %2, 23456\n"),
        "{at}"
    );
    assert!(
        at.contains("select i1 %osprey.only.8, i32 %osprey.other.8, i32 7\n"),
        "{at}"
    );
    let (first, second) = (text("rule", "without-1"), text("rule", "without-2"));
    assert!(
        !first.contains("store i32") && first.contains("memset"),
        "{first}"
    );
    assert!(
        second.contains("store i32") && !second.contains("memset"),
        "{second}"
    );
    assert!(
        second.contains("lifetime"),
        "a lifetime says nothing about the answer"
    );
}

/// [PROOF-COVERAGE-USELESS] A function that answers the same for every input, or hands back what it was given, stays inside every limit.
#[test]
fn a_function_is_also_made_useless() {
    let zero = text("rule", "always-0");
    assert_eq!(zero.matches("  ret i32 0\n").count(), 2, "{zero}");
    assert!(
        zero.contains("store i32 1") && !zero.contains("range("),
        "{zero}"
    );
    assert!(text("sum", "always-0").contains("ret i64 0\n"));
    assert!(text("sum", "same-as-a").contains("ret i64 %a\n"));
    assert!(text("sum", "same-as-b").contains("ret i64 %b\n"));
    assert!(text("flag", "always-true").contains("ret i1 true\n"));
    assert!(text("flag", "always-false").contains("ret i1 false\n"));
    assert!(text("half", "always-0").contains("ret double 0.0\n"));
    // What says no more than the function itself is no break of it.
    assert_eq!(names("zero"), ["everywhere"]);
    assert!(!names("same").contains(&"same-as-a".to_owned()));
    // One that answers nothing does nothing any more, and one that never did has no such copy.
    let idle = text("fill", "does-nothing");
    assert!(
        idle.starts_with("define void @fill(") && !idle.contains("store"),
        "{idle}"
    );
    assert!(text("home", "always-none").contains("ret ptr null\n"));
    // Something that it is given makes no difference to it.
    assert!(text("sum", "ignores-b-0").contains("  %c = add i64 %a, 0\n"));
    assert!(text("sum", "ignores-a-2147483647").contains("  %c = add i64 2147483647, %b\n"));
    assert!(text("fill", "ignores-n-true").contains("select i1 true, i64 %n.wide, i64 0\n"));
    assert!(text("half", "ignores-a-0.0").contains("ret double 0.0\n"));
    assert_eq!(names("home"), ["everywhere", "always-none"]);
}

#[test]
fn each_type_of_answer_has_another_one() {
    assert_eq!(names("link"), ["everywhere"]);
    assert!(text("link", "everywhere").contains("select i1 true, i8* null, i8* null\n"));
    assert!(text("flag", "everywhere").contains("xor i1 %a, true"));
    assert!(text("half", "everywhere").contains("fadd double %a, 1.0"));
    assert_eq!(names("nothing"), Vec::<String>::new());
    assert!(of(IR, "absent").is_err());
}
