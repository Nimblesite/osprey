//! [MATH-CODE] The code written from the sources that ship, built and run. Every expected answer is written out
//! here from what the source says it is for, or worked out by Rust's own integers and queues, never by the generator.
#![expect(clippy::expect_used, reason = "a failed step is the test failure")]

use osprey_lean::{generate_llvm, generate_rust, generate_trees, CStyle, Lean, TreeStyle};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder of the toolchain, from this crate's root.
fn shipped(path: &str) -> (PathBuf, String) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    let text = std::fs::read_to_string(&file).expect("a shipped Lean source");
    (file, text)
}

/// A scratch folder that goes when the test is over.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("osprey-lean-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        Self(dir)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let file = self.0.join(name);
        std::fs::write(&file, text).expect("the source is written");
        file
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// What `command` printed, or the test's failure with what it complained about.
fn printed(command: &mut Command) -> String {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().expect("the program starts");
    let complaint = String::from_utf8_lossy(&stderr);
    assert!(status.success(), "{command:?}: {complaint}");
    String::from_utf8(stdout).expect("plain text")
}

/// Builds `source` with every warning an error and undefined behaviour fatal, and runs it.
fn run_c(name: &str, source: &str) -> String {
    let scratch = Scratch::new(name);
    let head = "#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n";
    let file = scratch.write("cases.c", &[head, source].concat());
    let binary = scratch.0.join("cases");
    let flags = [
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-Wno-unused-function",
    ];
    let sanitized = ["-fsanitize=undefined", "-fsanitize-trap=undefined"];
    let compiler = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let mut build = Command::new(compiler);
    let said = printed(
        build
            .args(flags)
            .args(sanitized)
            .arg(&file)
            .arg("-o")
            .arg(&binary),
    );
    assert_eq!(said, "", "a compiler with nothing to say");
    printed(&mut Command::new(&binary))
}

/// Builds `source` as a Rust program and runs it.
fn run_rust(name: &str, source: &str) -> String {
    let scratch = Scratch::new(name);
    let file = scratch.write("cases.rs", source);
    let binary = scratch.0.join("cases");
    let compiler = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let mut build = Command::new(compiler);
    let said = printed(
        build
            .args(["--edition", "2021"])
            .arg(&file)
            .arg("-o")
            .arg(&binary),
    );
    assert_eq!(said, "", "a compiler with nothing to say");
    printed(&mut Command::new(&binary))
}

fn c_of(path: &str, prefix: &str) -> String {
    let (file, text) = shipped(path);
    let lean = Lean::read(file, &text).expect("the fragment");
    let style = CStyle {
        prefix,
        qualifier: "static",
    };
    lean.c(style).expect("the C target takes it")
}

/// A queue's steps: a number to put, or a take. Buffers fill, run empty and go round their end.
fn steps() -> Vec<Option<i64>> {
    let mut steps = vec![None, None];
    for round in 0..7_i64 {
        steps.extend((0..=round).map(|n| Some(round * 10 + n)));
        steps.extend((0..round).map(|_| None));
    }
    steps.extend([None; 9]);
    steps
}

/// [MATH-CODE-RECORD] [MATH-CODE-CELLS] A channel's buffer in C answers every step as Rust's own queue does.
#[test]
fn the_c_of_a_channel_is_a_bounded_queue() {
    let given: Vec<String> = steps()
        .iter()
        .map(|step| step.map_or("-1".to_owned(), |n| n.to_string()))
        .collect();
    let driver = format!(
        r#"
int main(void) {{
  static const int64_t steps[] = {{{}}};
  for (int64_t room = 1; room <= 5; room++) {{
    int64_t cells[5] = {{0}};
    t_buffer buffer = t_fresh(room, cells);
    for (unsigned i = 0; i < sizeof steps / sizeof *steps; i++) {{
      if (steps[i] < 0) {{
        bool some = t_non_empty(buffer);
        printf("%lld ", some ? (long long)t_front(buffer) : -1LL);
        buffer = t_take(buffer);
      }} else {{
        printf("%d ", (int)t_accepts(buffer));
        buffer = t_put(buffer, steps[i]);
      }}
      printf("%lld\n", (long long)buffer.count);
    }}
  }}
  return 0;
}}
"#,
        given.join(", ")
    );
    let mut wanted = Vec::new();
    for room in 1..=5 {
        let mut queue = VecDeque::new();
        for step in steps() {
            let answer = match step {
                Some(value) => {
                    let fits = queue.len() < room;
                    queue.extend(fits.then_some(value));
                    i64::from(fits)
                }
                None => queue.pop_front().unwrap_or(-1),
            };
            wanted.push(format!("{answer} {}", queue.len()));
        }
    }
    let seen = run_c(
        "channel",
        &(c_of("compiler/runtime/channel_rules.lean", "t_") + &driver),
    );
    assert_eq!(seen.lines().collect::<Vec<_>>(), wanted);
}

/// [BUILTIN-PROCESS-RECYCLE] A handle reaches its record from its place to its release, and never again.
#[test]
fn the_c_of_the_process_table_keeps_a_released_handle_dead() {
    let driver = r#"
static int64_t slots[T_TABLE_SLOTS];
int main(void) {
  t_table table = {.next = 1, .pending = 0, .holds = slots};
  int64_t first = t_claimed(table);
  table = t_after_claim(table);
  printf("%lld %d %d ", (long long)first, (int)t_handle_live(table, first), (int)t_places(table));
  table = t_after_place(table);
  printf("%d %d\n", (int)t_handle_live(table, first), (int)t_places(table));
  table = t_after_release(table, 1001);
  printf("%d ", (int)t_handle_live(table, first));
  table = t_after_release(table, first);
  printf("%d\n", (int)t_handle_live(table, first));
  table.next = 1001;
  int64_t again = t_claimed(table);
  table = t_after_place(t_after_claim(table));
  printf("%lld %d %d ", (long long)again, (int)t_handle_live(table, again), (int)t_handle_live(table, first));
  table.next = 2001;
  printf("%lld ", (long long)t_claimed(table));
  table.next = INT64_MAX;
  printf("%lld ", (long long)t_claimed(table));
  table = t_after_release(table, INT64_MIN);
  printf("%d %d\n", (int)t_handle_live(table, again), (int)t_handle_live(table, 0));
  return 0;
}
"#;
    let seen = run_c(
        "table",
        &(c_of("compiler/runtime/process_table.lean", "t_") + driver),
    );
    let wanted = "1 0 1 1 0\n1 0\n1001 1 0 0 -2 1 0\n";
    assert_eq!(seen, wanted);
}

/// Each line that the Rust of an [`osprey_lean::Agreement`] prints, as a name, its inputs and its answer.
fn answers(path: &str) -> Vec<(String, Vec<i128>, String)> {
    let (file, text) = shipped(path);
    let programs = Lean::read(&file, &text).and_then(|lean| lean.agreement());
    let programs = programs.expect("every definition is over integers");
    let stem = file
        .file_stem()
        .expect("a file")
        .to_string_lossy()
        .into_owned();
    assert!(programs
        .lean
        .starts_with(&format!("import {stem}\n\ndef main : IO Unit := do\n")));
    let seen = run_rust(&stem, &programs.rust);
    let line = |line: &str| {
        let (call, answer) = line.split_once(" = ").expect("an answer");
        let mut words = call.split(' ');
        let name = words.next().expect("a name").to_owned();
        let inputs = words.map(|word| word.parse().expect("a number")).collect();
        (name, inputs, answer.to_owned())
    };
    seen.lines().map(line).collect()
}

/// [MATH-CODE-RUST-AGREES] The program that is held to Lean runs the generated Rust on every edge word.
#[test]
fn the_rust_of_constant_folding_is_exact_on_every_edge() {
    let all = answers("crates/osprey-types/src/arithmetic/fold_math.lean");
    assert_eq!(
        all.len(),
        7 * 17 * 17 + 2 * 17,
        "seven definitions of two words and two of one"
    );
    for (name, inputs, answer) in all {
        let exact = match (name.trim_end_matches("Fits"), inputs.as_slice()) {
            ("sum", [a, b]) => Some(a + b),
            ("difference", [a, b]) => Some(a - b),
            ("product", [a, b]) => Some(a * b),
            ("negation", [a]) => Some(-a),
            // Lean's quotient by zero is zero, so the remainder is the whole number.
            ("remainder", [a, 0]) => Some(*a),
            ("remainder", [a, b]) => Some(a % b),
            _ => None,
        };
        let word = i64::try_from(exact.expect("a definition of the file"));
        if name.ends_with("Fits") {
            assert_eq!(answer, word.is_ok().to_string(), "{name} {inputs:?}");
        } else if let Ok(word) = word {
            assert_eq!(answer, word.to_string(), "{name} {inputs:?}");
        }
    }
}

/// [MATH-CODE-RUST-AGREES] The same for unsigned words: a record's layout is the least multiple that is not below.
#[test]
fn the_rust_of_record_layout_rounds_up_on_every_edge() {
    let all = answers("crates/osprey-codegen/src/c_struct/layout_math.lean");
    assert_eq!(all.len(), 5 * 13 * 13, "five definitions of two words");
    for (name, inputs, answer) in all {
        let (offset, by) = match inputs.as_slice() {
            [offset, by] => Some((*offset, *by)),
            _ => None,
        }
        .expect("two words");
        let step = by.max(1);
        let rounded = (offset + step - 1) / step * step;
        let exact = match name.as_str() {
            "padding" => Some(rounded - offset),
            "aligned" | "alignedFits" => Some(rounded),
            "fieldEnd" | "endFits" => Some(offset + by),
            _ => None,
        };
        let word = u64::try_from(exact.expect("a definition of the file"));
        if name.ends_with("Fits") {
            assert_eq!(answer, word.is_ok().to_string(), "{name} {inputs:?}");
        } else if let Ok(word) = word {
            assert_eq!(answer, word.to_string(), "{name} {inputs:?}");
        }
    }
}

const TYPES: &str = "crates/osprey-types/src/type_rules.lean";
const KNOTS: &str = "crates/osprey-types/src/effect_rows/positivity.lean";

const TYPE_DRIVER: &str = r#"
use rules::{any_type_var, has_type_var, map_type_vars, vars_of, Type};
use std::collections::BTreeMap;

fn con(name: &str, args: Vec<Type>) -> Type {
    Type::Con { name: name.to_owned(), args }
}

fn arrow(param: Type, ret: Type) -> Type {
    Type::Fun { params: vec![param], ret: Box::new(ret) }
}

fn main() {
    let fields = BTreeMap::from([("a".to_owned(), Type::Var(3)), ("b".to_owned(), con("int", vec![]))]);
    let record = Type::Record { name: "R".to_owned(), fields };
    let union = Type::Union { name: "U".to_owned(), variants: vec![record, con("List", vec![Type::Var(1)])] };
    let whole = arrow(Type::Var(1), arrow(union, Type::Var(2)));
    println!("{:?} {}", vars_of(&whole), has_type_var(&whole));
    println!("{} {}", any_type_var(&whole, &mut |id| id == 2), any_type_var(&whole, &mut |id| id == 9));
    let plain = map_type_vars(&whole, &mut |id| con(&format!("T{id}"), vec![]));
    println!("{:?} {}", vars_of(&plain), has_type_var(&plain));
    let names = map_type_vars(&arrow(Type::Var(1), Type::Var(2)), &mut |id| con(&format!("T{id}"), vec![]));
    println!("{}", names == arrow(con("T1", vec![]), con("T2", vec![])));

    // type Fix = Roll { u: fn(Fix) -> int }, type Tree = Node { kids: List<Tree> }, type Nest<X> = { step: fn(X) -> int },
    // type Knot = { nest: Nest<Knot> }.
    let int = || con("int", vec![]);
    let written = BTreeMap::from([
        ("Fix".to_owned(), vec![arrow(con("Fix", vec![]), int())]),
        ("Tree".to_owned(), vec![con("List", vec![con("Tree", vec![])])]),
        ("Nest".to_owned(), vec![arrow(con("X", vec![]), int())]),
        ("Knot".to_owned(), vec![con("Nest", vec![con("Knot", vec![])])]),
    ]);
    let parameters = BTreeMap::from([("Nest".to_owned(), vec!["X".to_owned()])]);
    let owners = BTreeMap::from([("Roll".to_owned(), "Fix".to_owned()), ("Node".to_owned(), "Tree".to_owned())]);
    let places = knots::handed_places(&written, &parameters);
    println!("{}", places.len());
    for (constructor, field) in [
        ("Roll", arrow(con("Fix", vec![]), int())),
        ("Node", con("List", vec![con("Tree", vec![])])),
        ("Knot", con("Nest", vec![con("Knot", vec![])])),
        ("Tree", arrow(con("any", vec![]), int())),
        ("Tree", con("List", vec![con("Fix", vec![])])),
        ("Tree", arrow(int(), con("Tree", vec![]))),
    ] {
        print!("{} ", knots::call_knots(&written, &parameters, &owners, &places, constructor, &field));
    }
    println!();
}
"#;

/// [MATH-CODE-TREE] The checker's `Type`, the walks over it, and the search for types that hand themselves on.
#[test]
fn the_rust_of_the_type_rules_walks_every_type() {
    let ((rules, types), (search, knots)) = (shipped(TYPES), shipped(KNOTS));
    let style = TreeStyle {
        names: &[("Ty", "Type")],
        public: &["Ty", "mapTypeVars", "anyTypeVar", "hasTypeVar"],
        imports: &[],
    };
    let walks = generate_trees(rules, &types, style).expect("the type rules");
    let imports = [types.as_str()];
    let style = TreeStyle {
        public: &[],
        imports: &imports,
        ..style
    };
    let search = generate_trees(search, &knots, style).expect("the search");
    let program = format!(
        "#![allow(dead_code)]\nmod rules {{\nuse std::collections::BTreeMap;\n{walks}\n}}\nmod knots {{\nuse crate::rules::Type;\nuse std::collections::BTreeMap;\n{search}\n}}\n{TYPE_DRIVER}"
    );
    let wanted =
        "[1, 3, 2] true\ntrue false\n[] false\ntrue\n1\ntrue false true true true false \n";
    assert_eq!(run_rust("types", &program), wanted);
}

/// Set for a run of this test binary that stands for a build script.
const BUILDS: &str = "OSPREY_LEAN_TEST_BUILDS";

/// The build scripts' own entries write `OUT_DIR/<stem>.rs`, ask for a new build when a source changes, and name the
/// file they cannot read.
#[test]
fn a_build_script_writes_each_source_where_the_build_looks() {
    let fold = "../osprey-types/src/arithmetic/fold_math.lean";
    let knots = "../osprey-types/src/effect_rows/positivity.lean";
    let cursor = "../osprey-codegen/src/list_cursor/cursor_math.lean";
    let style = TreeStyle {
        names: &[("Ty", "Type")],
        public: &[],
        imports: &["../osprey-types/src/type_rules.lean"],
    };
    if std::env::var_os(BUILDS).is_some() {
        osprey_lean::build_rust(fold).expect("the folding rules");
        osprey_lean::build_llvm(cursor).expect("the cursor's rules");
        osprey_lean::build_trees(knots, style).expect("the search");
        let gone = osprey_lean::build_rust("src/gone.lean").expect_err("no such file");
        assert!(gone.starts_with("src/gone.lean: "), "{gone}");
        let missing = TreeStyle {
            imports: &["src/lost.lean"],
            ..style
        };
        let lost = osprey_lean::build_trees(knots, missing).expect_err("no such import");
        assert!(lost.starts_with("src/lost.lean: "), "{lost}");
        let refused = osprey_lean::build_rust(knots).expect_err("trees are no integers");
        assert!(refused.starts_with(&format!("{knots}: ")), "{refused}");
        return;
    }
    let scratch = Scratch::new("builds");
    let mut again = Command::new(std::env::current_exe().expect("this test"));
    let name = "a_build_script_writes_each_source_where_the_build_looks";
    let _ = again.args(["--exact", name, "--nocapture"]);
    let _ = again.env(BUILDS, "1").env("OUT_DIR", &scratch.0);
    let said = printed(&mut again);
    for source in [fold, knots, cursor].iter().chain(style.imports) {
        assert!(
            said.contains(&format!("cargo::rerun-if-changed={source}\n")),
            "{source}: {said}"
        );
    }
    let written =
        |stem: &str| std::fs::read_to_string(scratch.0.join(stem)).expect("the build wrote it");
    let (_, lean) = shipped("crates/osprey-types/src/arithmetic/fold_math.lean");
    assert_eq!(
        written("fold_math.rs"),
        generate_rust("fold_math.lean", &lean).expect("the folding rules")
    );
    assert!(written("cursor_math.rs").contains("[MATH-CODE-LLVM]"));
    assert!(written("positivity.rs").contains("fn call_knots("));
    let _ = again.env_remove("OUT_DIR");
    let failed = again.output().expect("this test starts");
    let complaint = String::from_utf8_lossy(&failed.stderr).into_owned();
    assert!(
        !failed.status.success() && complaint.contains("OUT_DIR: "),
        "{complaint}"
    );
}

/// [MATH-CODE-LLVM] The IR of the checked product that wasm32 gets, built by clang, against exact arithmetic.
#[test]
fn the_llvm_of_a_checked_product_reports_every_overflow() {
    let (_, text) = shipped("crates/osprey-codegen/src/arithmetic/checked_math.lean");
    let holder = generate_llvm("checked_math.lean", &text).expect("the LLVM target takes it");
    let print = "\nfn main() {\n    let each = |list: &[Generated]| for one in list { println!(\"{}\\n\", one.ir); };\n    each(MUL_SIGNED_WRAPS);\n    each(MUL_SIGNED_BY_PARTS);\n}\n";
    let ir = run_rust(
        "holder",
        &["#![allow(dead_code)]\n", &holder, print].concat(),
    );
    let entry = "define void @checked(i64 %a, i64 %b, ptr %product, ptr %past) {\n  %all = call { i64, i1 } @osp.CheckedMath.mulSignedByParts.i64(i64 %a, i64 %b)\n  %low = extractvalue { i64, i1 } %all, 0\n  %flag = extractvalue { i64, i1 } %all, 1\n  %word = zext i1 %flag to i64\n  store i64 %low, ptr %product\n  store i64 %word, ptr %past\n  ret void\n}\n";
    let edges = [
        i64::MIN,
        i64::MIN + 1,
        -3_037_000_500,
        -2_147_483_649,
        -2_147_483_648,
        -2,
        -1,
        0,
        1,
        2,
        2_147_483_647,
        2_147_483_648,
        3_037_000_500,
        i64::MAX,
    ];
    let list = edges.map(|edge| {
        if edge == i64::MIN {
            "INT64_MIN".to_owned()
        } else {
            format!("INT64_C({edge})")
        }
    });
    let driver = format!(
        "#include <stdint.h>\n#include <stdio.h>\nvoid checked(int64_t, int64_t, int64_t *, int64_t *);\nint main(void) {{\n  static const int64_t edges[] = {{{}}};\n  for (int i = 0; i < {n}; i++)\n    for (int j = 0; j < {n}; j++) {{\n      int64_t product, past;\n      checked(edges[i], edges[j], &product, &past);\n      printf(\"%lld %lld\\n\", (long long)product, (long long)past);\n    }}\n  return 0;\n}}\n",
        list.join(", "),
        n = edges.len()
    );
    let scratch = Scratch::new("llvm");
    let (ir, driver) = (
        scratch.write("checked.ll", &[&ir, entry].concat()),
        scratch.write("main.c", &driver),
    );
    let binary = scratch.0.join("cases");
    let mut build = Command::new("clang");
    let _ = build
        .args(["-O1", "-Wno-override-module"])
        .arg(ir)
        .arg(driver)
        .arg("-o")
        .arg(&binary);
    assert_eq!(printed(&mut build), "", "clang says nothing");
    let seen = printed(&mut Command::new(&binary));
    let mut lines = seen.lines();
    for a in edges {
        for b in edges {
            let past = i64::from(a.checked_mul(b).is_none());
            let wanted = format!("{} {past}", a.wrapping_mul(b));
            assert_eq!(lines.next(), Some(wanted.as_str()), "{a} * {b}");
        }
    }
    assert_eq!(lines.next(), None);
}
