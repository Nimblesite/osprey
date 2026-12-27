//! [MATH-CODE-C]: the C written from a Lean source computes what the Lean
//! means, on every pair of boundary values, with the undefined-behaviour
//! sanitizer set to stop the run. The expected values come from Rust's own
//! wrapping integer operations, written out here, never from the generator.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{CStyle, Lean};
use std::fmt::Write as _;
use std::process::Command;

const EDGES: [i64; 18] = [
    i64::MIN,
    i64::MIN + 1,
    -4_294_967_296,
    -65,
    -64,
    -63,
    -7,
    -2,
    -1,
    0,
    1,
    2,
    63,
    64,
    65,
    99,
    4_294_967_296,
    i64::MAX,
];

const DRIVER: &str = r#"
int main(void) {
  static const int64_t edges[] = {INT64_MIN, INT64_MIN + 1, -INT64_C(4294967296), -65, -64, -63, -7, -2, -1, 0,
                                  1, 2, 63, 64, 65, 99,
                                  INT64_C(4294967296), INT64_MAX};
  for (int i = 0; i < 18; i++) {
    for (int j = 0; j < 18; j++) {
      int64_t a = edges[i], b = edges[j];
      printf("%lld %lld %d %lld %lld %lld %lld %lld %lld\n", (long long)t_mix(a, b), (long long)t_quotient(a, b),
             (int)t_between(a, b), (long long)t_pick(a, b), (long long)t_choose(a > b, a, b),
             (long long)T_LEAST, (long long)t_same(a, b), (long long)t_shifted_left(a, b),
             (long long)t_shifted_right(a, b));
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
            "{mixed} {divided} {inside} {picked} {chosen} {} {} {} {}",
            i64::MIN,
            i32::from(a == b),
            a << (b & 63),
            a >> (b & 63)
        )
        .expect("a String takes every write");
    }
    out
}

#[test]
fn unsigned_shifts_take_the_count_modulo_64() {
    let source =
        "def up (a b : UInt64) : UInt64 := a <<< b\ndef down (a b : UInt64) : UInt64 := a >>> b\n";
    let lean = Lean::read("Unsigned.lean", source).expect("the fragment");
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    let generated = lean.c(style).expect("shifts are in the fragment");
    let driver = r#"
int main(void) {
  static const uint64_t counts[] = {0, 1, 63, 64, 65, UINT64_MAX};
  for (int i = 0; i < 6; i++)
    printf("%llu %llu\n", (unsigned long long)t_up(UINT64_MAX, counts[i]), (unsigned long long)t_down(UINT64_MAX, counts[i]));
  return 0;
}
"#;
    // A count of 64 is none, 65 is 1, and the largest one is 63.
    let all = u64::MAX;
    let (one, most) = ((all - 1, all >> 1), (1_u64 << 63, 1));
    let wanted: Vec<String> = [(all, all), one, most, (all, all), one, most]
        .iter()
        .map(|(up, down)| format!("{up} {down}\n"))
        .collect();
    for compiler in ["cc", "clang"] {
        let program = [&generated, driver].concat();
        assert_eq!(
            run_c(compiler, "unsigned", &program),
            wanted.concat(),
            "{compiler}"
        );
    }
}

/// C leaves `>>` on a negative number to the compiler, and both of these fill in the sign, so no answer shows it. The text
/// has to: a negative number is shifted as the unsigned complement that C does define.
#[test]
fn a_negative_number_is_never_shifted_right() {
    let source = "def down (a b : Int64) : Int64 := a >>> b\n";
    let lean = Lean::read("Signed.lean", source).expect("the fragment");
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    let generated = lean.c(style).expect("shifts are in the fragment");
    let shifts: Vec<&str> = generated
        .lines()
        .filter(|line| line.contains(">>"))
        .map(str::trim)
        .collect();
    assert_eq!(
        shifts,
        [
            "if (a >= 0) return a >> (b & 63);",
            "return -(int64_t)(~(uint64_t)a >> (b & 63)) - 1;",
        ]
    );
}

/// Every way to put a read behind a test. The driver hands each one no cells at all when the test says no.
const GUARDED: &str = "
def both (cells : Int64 → Int64) (n cap : Int64) : Bool := n < cap && cells n == 7
def either (cells : Int64 → Int64) (n cap : Int64) : Bool := n >= cap || cells n == 7
def cell (cells : Int64 → Int64) (n : Int64) : Int64 := cells n
def called (cells : Int64 → Int64) (n cap : Int64) : Bool := n < cap && (n < 0 || cell cells n == 7)
def early (cells : Int64 → Int64) (n cap : Int64) : Int64 :=
  let got := cells n
  if n < cap then got + got else 0
def joined (cells : Int64 → Int64) (n cap : Int64) : Bool :=
  let got := cells n
  let same := got == 7
  n < cap && same
def checked (n cap got : Int64) : Int64 :=
  let more := got + 1
  if n < cap then more else 0
def handed (cells : Int64 → Int64) (n cap : Int64) : Int64 := checked n cap (cells n)
def twice (cells : Int64 → Int64) (n cap : Int64) : Int64 :=
  if checked n cap (cell cells n) == 8 then 1 else checked n cap (cells n) - 1
def ignored (n got : Int64) : Int64 := n
def dropped (cells : Int64 → Int64) (n cap : Int64) : Int64 := ignored cap (cells n)
def wanted (cells : Int64 → Int64) (n cap : Int64) : Int64 :=
  let got := cells n
  if got < cap then got else cap
";

const GUARDED_DRIVER: &str = r#"
static void show(const char *what, int64_t *cells, int64_t n, int64_t cap) {
  printf("%s %d %d %d %lld %d %lld %lld %lld\n", what, t_both(cells, n, cap), t_either(cells, n, cap),
         t_called(cells, n, cap), (long long)t_early(cells, n, cap), t_joined(cells, n, cap),
         (long long)t_handed(cells, n, cap), (long long)t_twice(cells, n, cap), (long long)t_dropped(cells, n, cap));
}
int main(void) {
  int64_t cells[] = {5, 7};
  show("outside", 0, 2, 2);
  show("five", cells, 0, 2);
  show("seven", cells, 1, 2);
  printf("wanted %lld %lld\n", (long long)t_wanted(cells, 0, 6), (long long)t_wanted(cells, 1, 6));
  printf("alone %lld %lld\n", (long long)t_checked(1, 2, 3), (long long)t_ignored(9, 1));
  return 0;
}
"#;

#[test]
fn a_read_behind_a_test_stays_behind_it() {
    let lean = Lean::read("Guarded.lean", GUARDED).expect("the fragment");
    let style = CStyle {
        prefix: "t_",
        qualifier: "static",
    };
    let generated = lean.c(style).expect("every read has its place");
    // A read that every path needs is worked out once, before the test.
    let once = "const int64_t got = cells[n];\n  if (got < cap)";
    assert!(generated.contains(once), "{generated}");
    // Worked out by hand from the definitions; `outside` reads through a null pointer if any test is lost.
    let wanted =
        "outside 0 1 0 0 0 0 -1 2\nfive 0 0 0 10 0 6 5 2\nseven 1 1 1 14 1 8 1 2\nwanted 5 6\nalone 4 9\n";
    for compiler in ["cc", "clang"] {
        let program = [&generated, GUARDED_DRIVER].concat();
        assert_eq!(run_c(compiler, "guarded", &program), wanted, "{compiler}");
    }
}

/// `program` behind the headers it needs, built by `compiler` with
/// every warning an error and undefined behaviour fatal, then run: what it
/// printed.
fn run_c(compiler: &str, name: &str, program: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "osprey-lean-c-{name}-{compiler}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let (source, binary) = (dir.join("cases.c"), dir.join("cases"));
    let text = format!("#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n{program}");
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
        let seen = run_c(compiler, "edges", &[&generated, DRIVER].concat());
        assert_eq!(seen.lines().count(), EDGES.len() * EDGES.len());
        for ((got, want), (a, b)) in seen.lines().zip(wanted.lines()).zip(pairs()) {
            assert_eq!(
                got, want,
                "{compiler}: a = {a}, b = {b}: mix quotient between pick choose least same shiftedLeft shiftedRight"
            );
        }
    }
}
