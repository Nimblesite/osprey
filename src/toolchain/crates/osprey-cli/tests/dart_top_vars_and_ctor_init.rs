//! E2E regression tests for Dart mutable top-level variables (#739) and
//! constructor initializer arithmetic over `this.` formals (#742).

#[path = "common/repo_root.rs"]
mod repo_root;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;

type Checked<T = ()> = Result<T, Box<dyn Error>>;

fn run_target(target: &Path, memory: &str) -> Checked<std::process::Output> {
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(repo_root::repo_root())
        .arg(target)
        .args(["--run", "--quiet", &format!("--memory={memory}")])
        .env("OSPREY_ARC_DEBUG", "1")
        .output()?;
    Ok(out)
}

fn assert_prints(target: &Path, expected: &str) -> Checked {
    for memory in ["gc", "arc"] {
        let out = run_target(target, memory)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "{memory} failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert_eq!(stdout.trim(), expected, "{memory} output mismatch");
        if memory == "arc" {
            assert!(stderr.contains("0 live objects"), "ARC leaked:\n{stderr}");
        }
    }
    Ok(())
}

#[test]
fn top_level_mutable_vars_and_ctor_initializer_arithmetic_under_gc_and_arc() -> Checked {
    let dir = repo_root::repo_root().join(format!(
        "target/dart-top-vars-tests/{}-single",
        std::process::id()
    ));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir)?;
    let file = dir.join("main.dart");
    fs::write(
        &file,
        r"// osprey: flavor=dart
int counter = 0;
void inc() { counter = counter + 1; }
int _hits = 0;
int get hits => _hits;
set hits(int v) { _hits = v < 0 ? 0 : v; }
var total = 0;
String log = '';
int? cached;
void accumulate(int n) {
  for (var i = 1; i <= n; i++) {
    total += i;
  }
}
void append(String s) { log = '$log$s'; }
int shadowParam(int counter) {
  counter = counter + 100;
  return counter;
}
int shadowLocal() {
  var counter = 50;
  counter += 5;
  return counter;
}
class P {
  final int a;
  final int b;
  final int sum;
  P({required this.a, required this.b}) : sum = a + b;
  P.scaled({required this.a, required this.b}) : sum = a * 10 + b;
}
class M {
  int a;
  int b;
  int sum;
  M({required this.a, required this.b}) : sum = a + b;
  void bump(int d) { sum = sum + d; }
}
void main() {
  inc();
  inc();
  final before = counter++;
  final after = ++counter;
  print('$before $after $counter ${shadowParam(1)} ${shadowLocal()} $counter');
  hits = 5;
  hits += 2;
  print(hits);
  hits = -4;
  print(hits);
  final r = (hits = 3);
  print(r + hits);
  accumulate(4);
  append('a');
  append('b');
  cached ??= 9;
  cached ??= 99;
  final p = P(b: 2, a: 1);
  final q = P.scaled(b: 4, a: 3);
  final m = M(b: 7, a: 5);
  m.bump(8);
  print('$total $log ${cached ?? -1} ${p.sum} ${q.sum} ${m.sum}');
}
",
    )?;
    assert_prints(&file, "2 4 4 101 55 4\n7\n0\n6\n10 ab 9 3 34 20")?;
    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn top_level_mutable_vars_work_across_libraries_and_barrels_under_gc_and_arc() -> Checked {
    let dir = repo_root::repo_root().join(format!(
        "target/dart-top-vars-tests/{}-project",
        std::process::id()
    ));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(dir.join("lib"))?;
    fs::write(
        dir.join("osprey.toml"),
        "[project]\nname = \"top_var_proj\"\nsource_roots = [\".\"]\ndart_sources = [\"lib/state.dart\", \"lib/barrel.dart\", \"lib/main.dart\"]\nentry = \"lib/main.dart\"\n",
    )?;
    fs::write(
        dir.join("lib/state.dart"),
        r"int _secret = 10;
int get secret => _secret;
set secret(int v) { _secret = v < 0 ? 0 : v; }
int shared = 1;
void bumpShared(int d) { shared += d; }
",
    )?;
    fs::write(dir.join("lib/barrel.dart"), "export 'state.dart';\n")?;
    fs::write(
        dir.join("lib/main.dart"),
        r"import 'barrel.dart';
void main() {
  secret = 25;
  secret += 5;
  shared = 10;
  bumpShared(7);
  print('$secret $shared');
}
",
    )?;
    assert_prints(&dir, "30 17")?;
    drop(fs::remove_dir_all(&dir));
    Ok(())
}
