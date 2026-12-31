//! What a class passes to the constructor above it reaches the object
//! ([FLAVOR-DART-SUPER-VALUES]). Every expected output is what `dart run`
//! (Dart SDK 3.14.3) prints for the same program.
use super::{assert_dart_project, assert_flavored_output, refused_errors};

fn assert_dart(name: &str, source: &str, expected: &str) {
    assert_flavored_output(name, "dart", source, expected);
}

/// `super(…)` with literals, parameters, sums of them, named arguments and a
/// default the class above fills in.
#[test]
fn super_arguments_reach_the_fields_above() {
    assert_dart(
        "dart_super_arguments",
        r"
abstract class Base {
  final String name;
  final int n;
  final double w;
  Base(this.name, {this.n = 5, this.w = 1});
  String hi() => '$name $n $w';
}
class Literal extends Base { Literal() : super('kid'); }
class Passed extends Base { Passed(String s) : super(s); }
class Summed extends Base { Summed(String a, int b) : super(a + '?', n: b + 1, w: b * 0.5); }
class Own extends Base { final int age; Own(this.age) : super('own', n: age * 2); }
class Same extends Base { final int age; Same(int a, super.name) : age = a * 2; }
class Label extends Base { Label(int n) : super(of(n), w: 2); static String of(int n) => 'l$n'; }
class Implied extends Named { }
abstract class Named { final int legs; Named({this.legs = 4}); int twice() => legs * 2; }
class Bird extends Named { Bird() : super(legs: 2); }
void main() {
  for (final Base b in [Literal(), Passed('p'), Summed('s', 3), Own(6), Same(7, 'm'), Label(8)]) {
    print(b.hi());
  }
  print(Own(6).age + Same(7, 'm').age);
  print(Implied().twice() + Bird().twice() * 100);
}
",
        "kid 5 1.0\np 5 1.0\ns? 4 1.5\nown 12 1.0\nm 5 1.0\nl8 5 2.0\n20\n408\n",
    );
}

/// The class above computes its fields from what it is passed, and one level
/// up the next class does the same. A plain parameter is no field.
#[test]
fn every_constructor_of_the_chain_computes_its_own_fields() {
    assert_dart(
        "dart_super_chain",
        r"
abstract class Base {
  final String name;
  final int size;
  Base(String n) : name = '<$n>', size = n.length;
  Base.sized(this.name, this.size);
  Base.none() : name = 'none', size = 0;
  String hi() => '$name $size';
}
abstract class Mid extends Base {
  final int k;
  Mid(int x, String n, {required this.k}) : super(n + '-mid$x');
}
class Kid extends Mid { final int c; Kid({this.c = 7}) : super(c + 1, 'kid', k: c); }
class Sized extends Base { Sized(int x) : super.sized('s$x', x * x); }
class Blank extends Base { Blank() : super.none(); }
class Up extends Base { Up(super.n); }
class Both extends Base { final String name; Both() : name = 'mine', super('above'); }
void main() {
  final k = Kid();
  print('${k.hi()} ${k.k} ${k.c}');
  print('${Kid(c: 2).hi()} ${Kid(c: 2).k}');
  for (final Base b in [Sized(3), Blank(), Up('up'), Both()]) { print(b.hi()); }
}
",
        "<kid-mid8> 8 7 7\n<kid-mid3> 8 2\ns3 9\nnone 0\n<up> 2\nmine 5\n",
    );
}

/// A sealed class's subclass, from its unnamed and its named constructor.
#[test]
fn a_sealed_subclass_passes_values_up() {
    assert_dart(
        "dart_super_sealed",
        r"
sealed class Event {
  final String id;
  final int n;
  Event(String s, {this.n = 3}) : id = s + '!';
  String show() => '[$id $n]';
}
class Tap extends Event {
  final int x;
  Tap(this.x) : super('tap');
  Tap.twice(int y) : x = y * 2, super('of', n: y);
}
class Key extends Event { Key(String k) : super(k, n: 7); Key.up(super.s); }
void main() {
  final Event a = Tap(3);
  final Event b = Tap.twice(4);
  final Event c = Key('k');
  final Event d = Key.up('u');
  for (final Event e in [a, b, c, d]) {
    switch (e) {
      case Tap(x: final x): print('${e.show()} $x');
      case Key(): print(e.show());
    }
  }
}
",
        "[tap! 3] 3\n[of! 4] 8\n[k! 7]\n[u! 3]\n",
    );
}

/// Lists, maps, functions, `null`, a generic class and an object of the family.
#[test]
fn a_super_argument_may_have_any_type() {
    assert_dart(
        "dart_super_types",
        r"
abstract class Bag<T> {
  final T first;
  final List<T> rest;
  final T? last;
  Bag(this.first, this.rest, {this.last});
  int size() => rest.length + 1;
}
class Ints extends Bag<int> { Ints(int a) : super(a, [a, a + 1]); }
class Pair<U> extends Bag<U> { Pair(U a, U b) : super(b, [a]); }
class Lots<U> extends Bag<U> { Lots(super.first, super.rest, {super.last}); }
abstract class Run { final int Function(int) op; Run(this.op); int run(int x) => op(x); }
class Twice extends Run { Twice() : super((x) => x * 2); }
class Add extends Run { Add(int by) : super((x) => x + by); }
int inc(int x) => x + 1;
class Inc extends Run { Inc() : super(inc); }
abstract class Node {
  final int v;
  final Node? next;
  final Map<String, int> tags;
  Node(this.v, [this.next, this.tags = const {}]);
  int total() => v + tags.length + (next?.total() ?? 0);
}
class Leaf extends Node { Leaf(int v) : super(v); }
class Link extends Node { Link(int v, Node n) : super(v * 10, n, {'a': 1, 'b': 2}); }
void main() {
  print('${Ints(4).rest} ${Ints(4).size()}');
  final p = Pair('a', 'b');
  print(p.first + p.rest[0]);
  final q = Lots<int>(1, [2, 3], last: 4);
  print('${q.size()} ${q.last}');
  print(Twice().run(4) * 100 + Add(3).run(4) * 10 + Inc().run(4));
  print(Link(1, Leaf(5)).total());
}
",
        "[4, 5] 3\nba\n3 4\n875\n17\n",
    );
}

/// Each argument runs once, in the order Dart runs it, though several fields
/// read it.
#[test]
fn a_super_argument_runs_once_and_in_order() {
    assert_dart(
        "dart_super_order",
        r"
int calls = 0;
int next() { calls++; return calls; }
abstract class Base {
  final int a;
  final int b;
  final int c;
  Base({required int x, required this.b}) : a = x * 10, c = x + b;
  String hi() => '$a $b $c';
}
class Kid extends Base { Kid(int p, int q) : super(b: q, x: p); }
class Own extends Base { final int d; Own() : d = next(), super(b: next(), x: next()); }
void main() {
  print(Kid(next(), next()).hi());
  final own = Own();
  print('${own.d} ${own.hi()}');
  print(calls);
}
",
        "10 2 3\n3 50 4 9\n5\n",
    );
}

/// An exception's message, the usual reason to call `super(…)`.
#[test]
fn an_exception_keeps_the_message_it_passes_up() {
    assert_dart(
        "dart_super_exception",
        r"
abstract class Failure implements Exception {
  final String message;
  const Failure(this.message);
  @override
  String toString() => 'Failure: $message';
}
class Offline extends Failure { const Offline() : super('offline'); }
class Status extends Failure { final int code; Status(this.code) : super('status $code'); }
void main() {
  for (final code in [0, 404]) {
    try {
      if (code == 0) throw Offline();
      throw Status(code);
    } on Failure catch (e) {
      print('$e / ${e.message}');
    }
  }
}
",
        "Failure: offline / offline\nFailure: status 404 / status 404\n",
    );
}

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_super_files"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/base.dart", "lib/kid.dart", "lib/main.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/base.dart",
        r"
const _mark = '!';
const kEnd = '.';
String shape(String s) => '<$s>';
class Tone { final int v; const Tone(this.v); }
abstract class Base {
  static const pre = 'pre-';
  final String name;
  final int n;
  Base(String s, {this.n = 4}) : name = shape(pre + s + _mark);
  String hi() => '$name $n';
}
abstract class Toned { final Tone tone; const Toned({this.tone = const Tone(5)}); int get v => tone.v; }
abstract class Pile<T> { final List<T> all; Pile(T one) : all = twice(one); }
List<T> twice<T>(T one) => [one, one];
",
    ),
    (
        "lib/kid.dart",
        r"
import 'base.dart';
const _own = 'own';
int dbl(int x) => x * 2;
class Kid extends Base { static const st = 3; Kid(int k) : super(_own + kEnd, n: dbl(k) + st); }
class Soft extends Toned { Soft(); }
class Hard extends Toned { Hard(int k) : super(tone: Tone(dbl(k))); }
class Words extends Pile<String> { Words(String w) : super(w + kEnd); }
",
    ),
    (
        "lib/main.dart",
        r"
import 'kid.dart';
String shape(String s) => 'not this one';
void main() {
  final st = 100;
  final pre = 'local';
  print('${Kid(2).hi()} $st $pre');
  print('${Soft().v} ${Hard(4).v} ${Words('w').all} ${shape('')}');
}
",
    ),
];

/// A constructor reads the private names, constants and functions of its own
/// file, though the object is built in a file that imports none of them or has
/// others of the same name.
#[test]
fn a_constructor_reads_the_names_of_its_own_file() -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "dart_super_files",
        FILES,
        "<pre-own.!> 7 100 local\n5 8 [w., w.] not this one\n",
    )
}

/// What would run in no order or not at all is refused.
#[test]
fn a_body_no_call_would_run_is_refused() {
    const BASE: &str = "abstract class Base { final String name; Base(this.name); }\n";
    const BODY: &str = "a constructor body in a class with another above it is not supported yet";
    const ABOVE: &str =
        "a body, factory or redirect in a constructor that `super` calls is not supported yet";
    let build = "void main() { print(Kid('k').name); }\n";
    let cases = [
        (
            format!("{BASE}class Kid extends Base {{ Kid(super.name) {{ print('kid'); }} }}\n"),
            BODY,
        ),
        (
            format!(
                "{BASE}class Kid extends Base {{ Kid(String n) : super(n) {{ print(n); }} }}\n"
            ),
            BODY,
        ),
        (
            "abstract class Base { final String name; Base(this.name) { print('above'); } }\n\
             class Kid extends Base { Kid(super.name); }\n"
                .to_owned(),
            ABOVE,
        ),
    ];
    for (at, (classes, wanted)) in cases.iter().enumerate() {
        let source = format!("{classes}{build}");
        let errors = refused_errors(&format!("dart_super_body_{at}"), &source);
        assert!(
            errors.as_ref().is_ok_and(|errors| errors.contains(wanted)),
            "{source}\n{errors:?}"
        );
    }
}
