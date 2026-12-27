//! [MATH-CODE-C]: the C written from a Lean source computes what the Lean
//! means, on every pair of boundary values, with the undefined-behaviour
//! sanitizer set to stop the run. The expected values come from Rust's own
//! wrapping integer operations, written out here, never from the generator.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{CStyle, Lean};
use std::fmt::Write as _;
use std::process::Command;

const EDGES: [i64; 11] = [
    i64::MIN,
    i64::MIN + 1,
    -4_294_967_296,
    -2,
    -1,
    0,
    1,
    2,
    99,
    4_294_967_296,
    i64::MAX,
];

const DRIVER: &str = r#"
int main(void) {
  static const int64_t edges[] = {INT64_MIN, INT64_MIN + 1, -INT64_C(4294967296), -2, -1, 0, 1, 2, 99,
                                  INT64_C(4294967296), INT64_MAX};
  for (int i = 0; i < 11; i++) {
    for (int j = 0; j < 11; j++) {
      int64_t a = edges[i], b = edges[j];
      printf("%lld %lld %d %lld %lld %lld %lld\n", (long long)t_mix(a, b), (long long)t_quotient(a, b),
             (int)t_between(a, b), (long long)t_pick(a, b), (long long)t_choose(a > b, a, b),
             (long long)T_LEAST, (long long)t_same(a, b));
    }
  }
  return 0;
}
"#;

const fn mix(a: i64, b: i64) -> i64 {
    a.wrapping_mul(b).wrapping_add(a).wrapping_sub(b)
}

const fn quotient(a: i64, b: i64) -> i64 {
    if b == 0 {
        0
    } else {
        a.wrapping_div(b)
    }
}

const fn between(a: i64, b: i64) -> bool {
    (a <= b && b < 100) || a == i64::MIN || (a != b && a > b && b >= 0)
}

const fn pick(a: i64, b: i64) -> i64 {
    let gap = a.wrapping_sub(b);
    if between(a, b) {
        gap.wrapping_mul(gap)
    } else if gap < 0 {
        quotient(a, b)
    } else {
        mix(b, a)
    }
}

const fn choose(flag: bool, a: i64) -> i64 {
    let step = if flag {
        a.wrapping_add(1)
    } else {
        a.wrapping_sub(1)
    };
    step.wrapping_mul(2)
}

/// Every pair of boundary values, in the order the C driver prints them.
fn pairs() -> impl Iterator<Item = (i64, i64)> {
    EDGES
        .into_iter()
        .flat_map(|a| EDGES.into_iter().map(move |b| (a, b)))
}

fn expected() -> String {
    let mut out = String::new();
    for (a, b) in pairs() {
        let (mixed, divided, inside) = (mix(a, b), quotient(a, b), i32::from(between(a, b)));
        let (picked, chosen) = (pick(a, b), choose(a > b, a));
        writeln!(
            out,
            "{mixed} {divided} {inside} {picked} {chosen} {} {}",
            i64::MIN,
            i32::from(a == b)
        )
        .expect("a String takes every write");
    }
    out
}

/// The program made of `generated` and the driver, built by `compiler` with
/// every warning an error and undefined behaviour fatal, then run: what it
/// printed.
fn run_c(compiler: &str, generated: &str) -> String {
    let dir = std::env::temp_dir().join(format!("osprey-lean-c-{compiler}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let (source, binary) = (dir.join("cases.c"), dir.join("cases"));
    let text = format!(
        "#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n{generated}{DRIVER}"
    );
    std::fs::write(&source, text).expect("the C source is written");
    let built = Command::new(compiler)
        .args([
            "-std=c11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-fsanitize=undefined",
        ])
        // Trap rather than report: a clang without compiler-rt links it too.
        .arg("-fsanitize-trap=undefined")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("a C compiler runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(&binary).output().expect("the program runs");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    std::fs::remove_dir_all(&dir).expect("the scratch folder goes");
    String::from_utf8(ran.stdout).expect("digits and spaces")
}

#[test]
fn generated_c_computes_what_the_lean_means_on_every_boundary_pair() {
    let lean = Lean::read("c_cases.lean", include_str!("c_cases.lean")).expect("the fragment");
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    let generated = lean.c(style).expect("the C target takes every case");
    // The build's compiler, and clang, which warns where GCC does not and
    // builds the macOS runtime.
    let default = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let wanted = expected();
    for compiler in [default.as_str(), "clang"] {
        let seen = run_c(compiler, &generated);
        assert_eq!(seen.lines().count(), EDGES.len() * EDGES.len());
        for ((got, want), (a, b)) in seen.lines().zip(wanted.lines()).zip(pairs()) {
            assert_eq!(
                got, want,
                "{compiler}: a = {a}, b = {b}: mix quotient between pick choose least same"
            );
        }
    }
}
