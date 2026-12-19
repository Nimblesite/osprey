//! `operator ==(Object other)` with `other is C` ([FLAVOR-DART-EQUALITY],
//! [FLAVOR-DART-RUNTIME-TYPE]): Bookstore's `BookstoreAuth.operator ==`.
use super::effect_execution::assert_flavored_output;

const PROGRAM: &str = r"
class Auth {
  bool _signedIn = false;
  final String user;
  Auth(this.user);
  bool get signedIn => _signedIn;
  void signIn() {
    _signedIn = true;
  }
  @override
  bool operator ==(Object other) =>
      other is Auth && other._signedIn == _signedIn && other.user == user;
  @override
  int get hashCode => _signedIn.hashCode;
}
class Point {
  final int x;
  final int y;
  const Point(this.x, this.y);
  @override
  bool operator ==(Object other) {
    if (other is! Point) {
      return false;
    }
    return other.x == x && other.y == y;
  }
  @override
  int get hashCode => x * 31 + y;
}
void main() {
  final a = Auth('ann');
  final b = Auth('ann');
  final c = Auth('cat');
  print('${a == b} ${a != b} ${a == c} ${a != c}');
  a.signIn();
  print('${a == b} ${a != b} ${a.signedIn} ${b.signedIn}');
  b.signIn();
  print('${a == b} ${b == a} ${a == a}');
  const p = Point(1, 2);
  print('${p == const Point(1, 2)} ${p == Point(2, 1)} ${p != Point(1, 3)} ${Point(0, 0) == Point(0, 0)}');
  print('${a.hashCode} ${Auth('dan').hashCode} ${p.hashCode} ${7.hashCode} ${(-3).hashCode}');
}";

const EXPECTED: &str = "true false false true\nfalse true true false\ntrue true true\ntrue false true true\n1231 1237 33 7 -3\n";

#[test]
fn equality_override_tests_its_erased_object_operand_against_the_class() {
    assert_flavored_output("dart_equality_is", "dart", PROGRAM, EXPECTED);
}

/// A field, parameter or return typed as a sealed class's subclass holds a
/// value of the sealed union ([FLAVOR-DART-SEALED]): `adaptive_navigation`'s
/// `final FloatingActionButton? floatingActionButton`.
#[test]
fn sealed_variant_types_hold_values_of_their_union() {
    let program = r"
sealed class Widget {}
class Fab extends Widget {
  final String tooltip;
  const Fab(this.tooltip);
}
class Label extends Widget {
  final String text;
  const Label(this.text);
}
class Shell {
  final Fab? fab;
  final Label title;
  const Shell(this.title, this.fab);
}
Fab plus() => const Fab('add');
String describe(Widget w) => switch (w) {
  Fab(tooltip: final t) => 'fab:$t',
  Label(text: final t) => 'label:$t',
};
void main() {
  final withFab = Shell(const Label('home'), plus());
  final without = Shell(const Label('away'), null);
  print(describe(withFab.title));
  print(withFab.fab == null ? 'none' : 'some');
  print(without.fab == null ? 'none' : 'some');
  print(describe(plus()));
}";
    assert_flavored_output(
        "dart_sealed_variant_types",
        "dart",
        program,
        "label:home\nsome\nnone\nfab:add\n",
    );
}

/// `FutureOr<T>` is `T`, as `Future<T>` is ([FLAVOR-DART-ASYNC]), so testing
/// it against `T` is decided statically: `go_router`'s
/// `if (prevMatchListFuture is RouteMatchList)`.
#[test]
fn future_or_values_are_their_awaited_type() {
    let program = r"
import 'dart:async';
class Match {
  final String path;
  const Match(this.path);
}
FutureOr<Match> resolve(String path) => Match(path);
FutureOr<String?> redirect(bool go) => go ? '/home' : null;
String describe(FutureOr<Match> value) {
  if (value is Match) {
    return 'match ${value.path}';
  }
  return 'pending';
}
void main() {
  print(describe(resolve('/books')));
  final r = redirect(true);
  final n = redirect(false);
  print('${r is String?} ${n is String?} ${r is String} ${n is String}');
}";
    assert_flavored_output(
        "dart_future_or",
        "dart",
        program,
        "match /books\ntrue true true false\n",
    );
}

/// #738: a class with static members and an instance method, but no
/// constructor or instance field, is constructible; an all-static class
/// still has no instances.
#[test]
fn dart_classes_with_statics_and_instance_methods_construct() {
    assert_flavored_output(
        "dart_static_and_instance_members",
        "dart",
        r"
class B { static int n = 10; int go(int hits) { hits = hits + 1; return hits; } }
class C { static String tag() => 'c'; String me() => 'C${tag()}'; int plus(int k) => k + B.n; }
class D { static int count = 0; static void bump() { count++; } }
void main() {
  print('${B().go(40)}');
  print(B().go(1));
  print('${C().me()} ${C().plus(5)} ${C.tag()}');
  D.bump(); D.bump(); print(D.count);
}",
        "41\n2\nCc 15 c\n2\n",
    );
}

/// #721/#752: a named factory that forwards its parameters to a constructor
/// of its own class builds the record at the call site, so a callback that
/// writes a mutable store fits the field's effect row as a `this.` parameter
/// does. Positional and named forwarding, defaults, an omitted optional
/// callback, and a side-effecting argument that still runs in call order.
#[test]
fn dart_forwarding_factories_store_callbacks_like_field_formals() {
    assert_flavored_output(
        "dart_forwarding_factories",
        "dart",
        r"
typedef VoidCallback = void Function();

class Button {
  final VoidCallback? onPressed;
  final String label;
  final bool tonal;
  final int weight;
  const Button({required this.onPressed, required this.label}) : tonal = false, weight = 1;
  const Button.tonal({required this.onPressed, required this.label}) : tonal = true, weight = 2;
  factory Button.forwarded({required VoidCallback? onPressed, required String label, int weight = 5}) =>
      Button._(onPressed, label, true, weight);
  factory Button.quiet(String label, [VoidCallback? onPressed]) => Button._(onPressed, label, false, 0);
  const Button._(this.onPressed, this.label, this.tonal, this.weight);
}

class Counter {
  int taps = 0;
  final List<String> log = [];
  void bump() { taps = taps + 1; }
  String note(String s) { log.add(s); return s; }
}

void main() {
  final c = Counter();
  final buttons = [
    Button(onPressed: () { c.bump(); }, label: 'a'),
    Button.tonal(onPressed: () { c.bump(); c.bump(); }, label: 'b'),
    Button.forwarded(onPressed: () { c.taps = c.taps + 10; }, label: 'c'),
    Button.forwarded(label: c.note('d'), onPressed: () { c.taps = c.taps * 2; }, weight: 9),
    Button.quiet(c.note('e'), () { c.bump(); }),
    Button.quiet('f'),
    Button(onPressed: null, label: 'g'),
  ];
  for (final b in buttons) {
    b.onPressed?.call();
    print('${b.label} ${b.tonal} ${b.weight} ${c.taps} ${b.onPressed == null}');
  }
  print(c.log.join(','));
}",
        "a false 1 1 false\nb true 2 3 false\nc true 5 13 false\nd true 9 26 false\ne false 0 27 false\nf false 0 27 true\ng false 1 27 true\nd,e\n",
    );
}
