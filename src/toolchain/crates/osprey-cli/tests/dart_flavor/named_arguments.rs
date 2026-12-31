//! Named arguments run in the order a call writes them, and reach the parameter
//! they name ([FLAVOR-DART-IMPERATIVE], [FLAVOR-DART-FUNCTION-VALUES]). They ran
//! in the order of the parameters, and a function that is a value took them in
//! the order of the call. The expected output for `CALLS` and `VALUES` is Dart SDK 3.14.3's (`dart run`); `RIGHT_NAMES` exercises Osprey built-ins.
use super::assert_flavored_output;

const CALLS: &str = r"
int n = 0;
int tick() {
  n = n + 1;
  return n;
}

String say(String s) {
  print(s);
  return s;
}

String plain(int x, {int y = 0, int z = 0}) => '$x/$y/$z';
String texts({required String y, required String z}) => '$y/$z';
String lists({List<int> a = const [], int b = 0}) => '$a $b';
String nullable({int? a, double b = 0}) => '$a $b';
String later({required String Function() a, required int b}) => '${a()} $b';
T pick<T>({required T a, required T b}) => a;

class Point {
  final int y, z;
  const Point({required this.y, this.z = 0});
  Point.of({required this.y, required this.z});
  factory Point.swapped({required int a, required int b}) => Point(y: b, z: a);
  static String shown({int a = 0, int b = 0}) => '$a$b';
  String go({int a = 0, int b = 0}) => '$y$a$b';
  @override
  String toString() => '<$y $z>';
}

class Kept {
  int y = 0;
  int calls = 0;
  Kept({required int a, required int b}) {
    y = a * 10 + b;
  }
  String go({int a = 0, int b = 0}) {
    calls = calls + 1;
    return '$calls:$a$b';
  }
}

extension Shown on int {
  String shown({int a = 0, int b = 0}) => '$this$a$b';
}

abstract class Shape {
  String go({int a = 0, int b = 0});
}

class First extends Shape {
  @override
  String go({int a = 0, int b = 0}) => 'first $a$b';
}

class Second extends Shape {
  @override
  String go({int b = 0, int a = 0}) => 'second $a$b';
}

void main() {
  print(plain(tick(), z: tick(), y: tick()));
  print(plain(z: tick(), tick()));
  print(texts(z: say('first'), y: say('second')));
  print(lists(b: tick(), a: [tick()]));
  print(nullable(b: tick().toDouble(), a: tick()));
  print(later(b: tick(), a: () => '${tick()}'));
  print(pick(b: tick(), a: tick()));
  print(pick<int>(b: tick(), a: tick()));
  print(Point(z: tick(), y: tick()));
  print(Point.of(z: tick(), y: tick()));
  print(Point.swapped(b: tick(), a: tick()));
  print(Point.shown(b: tick(), a: tick()));
  print(Point(y: 7).go(b: tick(), a: tick()));
  final kept = Kept(b: tick(), a: tick());
  print('${kept.y} ${kept.go(b: tick(), a: tick())} ${kept.calls}');
  print(5.shown(b: tick(), a: tick()));
  for (final Shape shape in [First(), Second()]) {
    print(shape.go(b: tick(), a: tick()));
    print('${shape.go(b: 1, a: 2)} ${shape.go(b: 3)} ${shape.go(a: 4)}');
  }
  var i = 1;
  print(plain(0, z: i++, y: i));
  print(plain(0, z: i, y: i++));
  print(plain(0, z: n, y: tick()));
  print(n > 0 ? plain(0, z: tick(), y: tick()) : 'none');
  print([for (var at = 0; at < 2; at++) plain(at, z: tick(), y: tick())]);
  print('${tick()} ${plain(0, z: tick(), y: tick())} ${tick()}');
}
";

const CALLS_PRINTS: &str = "\
1/3/2
5/0/4
first
second
second/first
[7] 6
9 8.0
11 10
13
15
<17 16>
<19 18>
<20 21>
2322
72524
296 1:2928 1
53130
first 3332
first 21 first 03 first 40
second 3534
second 21 second 03 second 40
0/2/1
0/2/2
0/36/35
0/38/37
[0/40/39, 1/42/41]
43 0/45/44 46
";

const VALUES: &str = r"
int n = 0;
int tick() {
  n = n + 1;
  return n;
}

typedef Join = String Function({required int a, required int b});

String two({required int b, required int a}) => '$a$b';
String three(int x, {required int b, required int a}) => '$x$a$b';
String run(Join join) => join(b: 1, a: 2);
String shadowed({required int a, required int b}) => 'outer $a$b';

class Joins {
  final Join join;
  final String Function(int, {required int b, required int a}) other;
  Joins(this.join, this.other);
  static String fixed({required int b, required int a}) => 'fixed $a$b';
  String own({required int b, required int a}) => 'own $a$b';
  Join torn() => own;
}

void main() {
  String local({required int a, required int b}) => '$a$b';
  String mixed(int x, {required String s, required int k}) => '$x$s$k';
  final literal = ({required int b, required int a}) => '$a$b';
  final torn = two;
  final placed = three;
  final fixed = Joins.fixed;
  final Join named = ({required int b, required int a}) => '$a$b';
  print('${local(b: 1, a: 2)} ${local(a: 2, b: 1)}');
  print('${mixed(3, k: 1, s: 'x')} ${mixed(s: 'y', 4, k: 2)}');
  print('${literal(b: 1, a: 2)} ${literal(a: 2, b: 1)}');
  print('${torn(b: 1, a: 2)} ${torn(a: 2, b: 1)}');
  print('${placed(0, b: 1, a: 2)} ${placed(b: 1, 0, a: 2)}');
  print('${fixed(b: 1, a: 2)} ${named(b: 1, a: 2)}');
  print('${run(two)} ${run(local)} ${run(literal)} ${run(named)}');
  print(run(({required int b, required int a}) => '$a$b'));
  final joins = Joins(two, three);
  print('${joins.join(b: 1, a: 2)} ${joins.other(0, b: 1, a: 2)}');
  print(joins.torn()(b: 1, a: 2));
  print(local(b: tick(), a: tick()));
  print(placed(b: tick(), tick(), a: tick()));
  print(((int x, {required int z, required int y}) => '$x$y$z')(z: tick(), y: tick(), tick()));
  String inner() {
    String shadowed(int x, {required int d, required int c}) => 'inner $x$c$d';
    return shadowed(1, d: 2, c: 3);
  }

  print('${shadowed(b: 1, a: 2)} ${inner()}');
}
";

const VALUES_PRINTS: &str = "\
21 21
3x1 4y2
21 21
21 21
021 021
fixed 21 21
21 21 21 21
21
21 021
own 21
21
453
876
outer 21 inner 132
";

/// Functions, constructors, methods, overrides that list their parameters in
/// another order, extensions, and calls inside other expressions.
#[test]
fn named_arguments_run_as_they_are_written() {
    assert_flavored_output("dart_named_arguments", "dart", CALLS, CALLS_PRINTS);
}

/// Local functions, closures, fields, parameters and tear-offs.
#[test]
fn function_values_take_arguments_by_name() {
    assert_flavored_output("dart_named_function_values", "dart", VALUES, VALUES_PRINTS);
}

/// Names that are right stay right through a second name, a shadowed one and a
/// function value, whatever order the call gives them in.
const RIGHT_NAMES: &str = "String pad(String s, {int by = 0}) => '$s$by';
String each(String Function(String) snip) => snip(' b ');
void main() {
  final snip = trim; final again = snip; final grab = take;
  print('[${snip(s: ' a ')}${again(s: ' c ')}]');
  print(grab(n: 2, s: 'hello') + grab('hello', n: 1));
  print(each((s) => again(s: s)));
  final f = ({int b = 0, required int a}) => a - b;
  print(f(b: 1, a: 3));
  { final snip = pad; print(snip('x', by: 3)); }
  var last = trim; print(last(' d ')); last = pad2; print(last('e'));
}
String pad2(String s) => '$s!';
";

#[test]
fn dart_passes_right_names_through_any_name() {
    assert_flavored_output(
        "dart_right_names",
        "dart",
        RIGHT_NAMES,
        "[ac]\nheh\nb\n2\nx3\nd\ne!\n",
    );
}
