//! An assignment gives a function away as an argument does, so what it changes
//! counts wherever something is called that may call it: for a loop
//! ([FLAVOR-DART-CHANGED-WHILE-LOOPING]), for lazy code
//! ([FLAVOR-DART-LAZY-READS]) and for a function that goes on reading what it was
//! given ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::assert_flavored_output;
use super::kept_calls::LOOP;
use super::lazy_reads::{refuses, Cases, LAZY};

const READS: &str = "calls a function that something else holds";

const S: &str = "class S { void Function() f = () {}; void Function()? g; \
    List<void Function()> fs = []; void go() { f(); } void maybe() { g?.call(); } \
    void all() { for (final f in fs) { f(); } } void put(void Function() f) { this.f = f; } \
    set by(void Function() f) { this.f = f; } } \
    void each(List<void Function()> fs) { for (final f in fs) { f(); } } ";

const TOP: &str = "final t = [1]; int n = 1; void grow() { t.add(2); } void deep() { grow(); } \
    void up() { n = 2; } class S { void Function() f; S(this.f); void go() { f(); } } \
    void walk(S s) { for (final x in t) { s.go(); print(x); } } ";

const WALKS: &str = "class S { void Function() f = () {}; void go() { f(); } } \
    void walk(List<int> l, S s) { for (final x in l) { s.go(); print(x); } } \
    void each(List<int> l, S s) { l.forEach((x) { s.go(); print(x); }); } \
    void read(List<int> l, S s) { s.go(); print(l); } void mid(List<int> l, S s) { walk(l, s); } \
    void own(List<int> l) { final s = S(); s.f = () { l.add(2); }; walk(l, s); } \
    class W { final List<int> l; W(this.l); void walk(S s) { for (final x in l) { s.go(); print(x); } } } ";

const IN_THE_LOOP: Cases<12> = [
    (LOOP, S, "final s = S(); s.f = () { c.add(2); }; for (final x in c) { s.go(); print(x); }"),
    (LOOP, S, "final s = S()..f = () { c.add(2); }; for (final x in c) { s.go(); print(x); }"),
    (LOOP, S, "final s = S(); s.g = () { c.add(2); }; for (final x in c) { s.maybe(); print(x); }"),
    (LOOP, S, "final s = S(); s.g ??= () { c.add(2); }; for (final x in c) { s.maybe(); print(x); }"),
    (LOOP, S, "final s = S(); s.by = () { c.add(2); }; for (final x in c) { s.go(); print(x); }"),
    (LOOP, S, "final s = S(); s.put(() { c.add(2); }); for (final x in c) { s.go(); print(x); }"),
    (LOOP, S, "final s = S(); void add() { c.add(2); } s.f = add; for (final x in c) { s.go(); print(x); }"),
    (LOOP, S, "final s = S(); for (final x in c) { s.f = () { c.clear(); }; s.go(); print(x); }"),
    (LOOP, S, "final s = S(); s.fs.add(() { c.add(2); }); for (final x in c) { s.all(); print(x); }"),
    (LOOP, S, "final s = S(); s.fs = [() { c.add(2); }]; for (final x in c) { s.all(); print(x); }"),
    (LOOP, S, "final fs = <void Function()>[]; fs.add(() { c.add(2); }); for (final x in c) { each(fs); print(x); }"),
    (LAZY, S, "var h = 1; final s = S(); s.f = () { h = 2; }; final g = c.map((e) => e + h); s.go(); print(g.toList());"),
];

const FROM_THE_TOP: Cases<6> = [
    (
        LOOP,
        TOP,
        "final s = S(grow); for (final x in t) { s.go(); print(x); } print(c);",
    ),
    (
        LOOP,
        TOP,
        "final s = S(deep); for (final x in t) { s.go(); print(x); } print(c);",
    ),
    (
        LOOP,
        TOP,
        "final s = S(up); s.f = grow; for (final x in t) { s.go(); print(x); } print(c);",
    ),
    (
        LAZY,
        TOP,
        "final s = S(grow); s.f = up; final g = c.map((e) => e + n); s.go(); print(g.toList());",
    ),
    (READS, TOP, "walk(S(grow)); print(c);"),
    (
        READS,
        TOP,
        "final s = S(up); s.f = deep; walk(s); print(c);",
    ),
];

const IN_A_FUNCTION: Cases<6> = [
    (
        READS,
        WALKS,
        "final s = S(); s.f = () { c.add(2); }; walk(c, s);",
    ),
    (
        READS,
        WALKS,
        "final s = S(); s.f = () { c.add(2); }; each(c, s);",
    ),
    (
        READS,
        WALKS,
        "final s = S(); s.f = () { c.add(2); }; read(c, s);",
    ),
    (
        READS,
        WALKS,
        "final s = S(); s.f = () { c.add(2); }; mid(c, s);",
    ),
    (
        READS,
        WALKS,
        "final s = S(); s.f = () { c.add(2); }; W(c).walk(s);",
    ),
    (READS, WALKS, "own(c);"),
];

#[test]
fn an_assigned_function_may_run_in_a_loop() -> std::io::Result<()> {
    refuses("assigned_functions", IN_THE_LOOP)
}

#[test]
fn a_function_that_changes_a_top_level_list_is_followed() -> std::io::Result<()> {
    refuses("top_functions", FROM_THE_TOP)
}

#[test]
fn a_held_function_may_change_what_another_one_reads() -> std::io::Result<()> {
    refuses("held_functions", IN_A_FUNCTION)
}

const RUNS: &str = r"
class S {
  void Function() f = () {};
  void go() { f(); }
}
final log = <int>[];
void note() { log.add(7); }
void walk(List<int> l, S s) {
  for (final x in l) { s.go(); print(x); }
}
void main() {
  final c = [1, 2];
  final out = <int>[];
  var n = 0;
  final s = S();
  s.f = () { out.add(n); n = n + 1; };
  for (final x in c) { s.go(); print(x); }
  walk(c, s);
  print('$n $out');
  s.f = note;
  walk(c, s);
  print(log);
  s.f = () { c.add(9); };
  for (final x in c.toList()) { s.go(); print(x); }
  s.go();
  print(c);
}
";

#[test]
fn an_assigned_function_that_changes_something_else_runs() {
    let says = "1\n2\n1\n2\n4 [0, 1, 2, 3]\n1\n2\n[7, 7]\n1\n2\n[1, 2, 9, 9, 9]\n";
    assert_flavored_output("dart_assigned_functions", "dart", RUNS, says);
}
