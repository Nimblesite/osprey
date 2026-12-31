//! A function kept in a field, a list or a parameter runs wherever that is
//! called. What it changes counts there: for what lazy code reads
//! ([FLAVOR-DART-LAZY-READS]) and for the list a loop goes over
//! ([FLAVOR-DART-CHANGED-WHILE-LOOPING]).
#[path = "assigned_functions.rs"]
mod assigned_functions;
#[path = "function_calls.rs"]
mod function_calls;

use super::assert_flavored_output;
use super::lazy_reads::{refuses, Cases, LAZY};

const LOOP: &str = "may get another length while a loop goes over it";
const TEXT: &str = "that a later value of the same text reads";

const KEPT: &str = "int n = 1; void up() { n = 2; } void run(void Function() f) { f(); } \
    void each(List<void Function()> fs) { for (final f in fs) { f(); } } \
    void late(void Function() f) { final g = [1].map((e) => e + n); f(); print(g.toList()); } \
    class F { final void Function() f; F(this.f); void go() { f(); } void deep() { go(); } \
    String toString() { f(); return 'f'; } } ";

const CASES: Cases<14> = [
    (LAZY, KEPT, "var h = 1; final f = F(() { h = 2; }); final g = c.map((e) => e + h); f.go(); print(g.toList());"),
    (LAZY, KEPT, "var h = 1; final f = F(() { h = 2; }); final g = c.map((e) => e + h); f.deep(); print(g.toList());"),
    (LAZY, KEPT, "var h = 1; final f = F(() { h = 2; }); final g = c.map((e) => e + h); print('$f'); print(g.toList());"),
    (LAZY, KEPT, "final f = F(() { n = 2; }); final g = c.map((e) => e + n); f.go(); print(g.toList());"),
    (LAZY, KEPT, "final f = F(up); final g = c.map((e) => e + n); f.go(); print(g.toList());"),
    (LAZY, KEPT, "var h = 1; final fs = [() { h = 2; }]; final g = c.map((e) => e + h); each(fs); print(g.toList());"),
    (LAZY, KEPT, "late(() { n = 2; }); print(c);"),
    (LOOP, KEPT, "final f = F(() { c.add(2); }); for (final x in c) { f.go(); print(x); }"),
    (LOOP, KEPT, "final f = F(() { c.add(2); }); for (final x in c) { f.deep(); print(x); }"),
    (LOOP, KEPT, "for (final x in c) { final f = F(() { c.add(2); }); f.go(); print(x); }"),
    (LOOP, KEPT, "for (final x in c) { run(() { c.add(2); }); print(x); }"),
    (TEXT, KEPT, "var h = 1; final f = F(() { h = 2; }); print('$f $h'); print(c);"),
    (TEXT, KEPT, "final f = F(() { n = 2; }); print('$f $n'); print(c);"),
    (TEXT, KEPT, "final f = F(up); print('$f $n'); print(c);"),
];

#[test]
fn what_a_kept_function_changes_counts_where_it_is_called() -> std::io::Result<()> {
    refuses("kept_calls", CASES)
}

const RUNS: &str = r"
int n = 1;
int m = 4;
class F {
  final void Function() f;
  F(this.f);
  void go() { f(); }
  String toString() { f(); return 'f'; }
}
void run(void Function() f) { f(); }
void main() {
  var h = 1;
  final out = <int>[];
  final c = [3, 1];
  final f = F(() { h = h + 1; n = n + 1; out.add(h); });
  final read = c.map((e) => e + m);
  final List<int> done = c.map((e) => e + h).toList();
  f.go();
  final List<int> now = read.toList();
  print('$now $done $h $n');
  for (final x in c) { f.go(); run(() { out.add(x); }); print(x); }
  print('$f $m ${c.length}');
  print('$h $n $out');
}
";

const RUNS_SAY: &str = "\
[7, 5] [4, 2] 2 2
3
1
f 4 2
5 5 [2, 3, 3, 4, 1, 5]
";

#[test]
fn a_kept_function_that_changes_something_else_runs() {
    assert_flavored_output("dart_kept_calls", "dart", RUNS, RUNS_SAY);
}
