use super::{assert_dart_project, assert_flavored_output};

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_casts"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/finish.dart", "lib/styles.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/finish.dart",
        r"
abstract class Finish {
  Finish();
}
class Holder {
  final Finish? finish;
  Holder(this.finish);
}
abstract class Measure<T> {
  final T value;
  Measure(this.value);
}
",
    ),
    (
        "lib/styles.dart",
        r"
import 'finish.dart';
class Matte extends Finish {
  Matte();
}
class Gloss extends Finish {
  Gloss();
}
class Exact extends Measure<double> {
  Exact(super.value);
}
class Wide extends Measure<num> {
  Wide(super.value);
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'finish.dart';
import 'styles.dart';

Matte check(Finish finish) => finish as Matte;
Holder observe(Holder holder) {
  print('receiver');
  return holder;
}
void main() {
  final Finish first = Matte();
  print(check(first).runtimeType);
  final Holder holder = Holder(Matte());
  final second = (observe(holder) as Holder).finish! as Matte;
  print(second.runtimeType);
  final Measure<num> measure = Exact(2.5);
  final narrowed = measure as Measure<double>;
  print('${narrowed.runtimeType} ${narrowed.value}');
  final Measure<num> wide = Wide(3.0);
  print(wide.runtimeType);
  final Holder other = Holder(Gloss());
  final wrong = other.finish! as Matte;
  print(wrong.runtimeType);
  print('unreachable');
}
",
    ),
];

/// [FLAVOR-DART-CHECKED-CAST]
#[test]
fn dart_cast_checks_the_actual_class_after_a_nullable_field_read(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "osprey_dart_cast",
        FILES,
        "Matte\nreceiver\nMatte\nExact 2.5\nWide\nUnhandled exception:\ntype 'Gloss' is not a subtype of type 'Matte' in type cast\n",
    )
}

const THIS_CAST_AND_IS_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_this_cast_and_is"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/anim.dart", "lib/ctrl.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/anim.dart",
        r"
abstract class Anim<T> {
  final T value;
  Anim(this.value);
  Anim<double> asDouble() {
    assert(this is Anim<double>);
    return this as Anim<double>;
  }
}
",
    ),
    (
        "lib/ctrl.dart",
        r"
import 'anim.dart';
class DoubleCtrl extends Anim<double> {
  DoubleCtrl(super.value);
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'anim.dart';
import 'ctrl.dart';

String checkNullable(double? value, String? label) {
  final a = value is double;
  final b = value is! double;
  final c = value is Null;
  final d = label is String;
  final e = label is! String;
  return '$a $b $c $d $e ${label is dynamic} ${value is! dynamic}';
}

String? observed(String trace, String? value) {
  print(trace);
  return value;
}

void main() {
  final ctrl = DoubleCtrl(4.5);
  final driven = ctrl.asDouble();
  print('${driven.runtimeType} ${driven.value}');
  print(checkNullable(1.5, 'ok'));
  print(checkNullable(null, null));
  print((observed('absent operand', null) as String?) is dynamic);
  print((observed('present operand', 'ok') as String?) is! dynamic);
  final double d = 2.0;
  final int n = 7;
  print('${d is double} ${d is num} ${d is String} ${n is int} ${n is num} ${n is double} ${n is! String}');
}
",
    ),
];

/// [FLAVOR-DART-CHECKED-CAST] [FLAVOR-DART-RUNTIME-TYPE]
#[test]
fn dart_this_vtable_cast_and_nullable_scalar_is_tests() -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "osprey_dart_this_cast",
        THIS_CAST_AND_IS_FILES,
        "DoubleCtrl 4.5\ntrue false false true false true false\nfalse true true false true true false\nabsent operand\ntrue\npresent operand\nfalse\ntrue true false true true false true\n",
    )
}

/// #727: `x ??= v` and `if (x == null) { x = v; }` promote a nullable local or
/// parameter to non-null after them, as Dart does; a fill inside one branch
/// leaves it nullable.
#[test]
fn dart_if_null_fills_promote_nullable_locals_and_parameters() {
    assert_flavored_output(
        "dart_if_null_fills_promote",
        "dart",
        r"
double second({List<double>? w}) {
  w ??= [1.0, 2.0];
  return w[1];
}
int bump(int? n) {
  if (n == null) {
    n = 7;
  }
  return n + 1;
}
String greet(String? who) {
  if (null == who) {
    print('filling');
    who = 'world';
  }
  return 'hi ${who.toUpperCase()}';
}
int? maybe(int? n, bool fill) {
  if (fill) {
    n ??= 5;
  }
  return n;
}
int total(List<int> xs) {
  var sum = 0;
  for (final x in xs) {
    int? v = x > 1 ? x : null;
    v ??= 10;
    sum = sum + v;
  }
  return sum;
}
void main() {
  print('${second()} ${second(w: [3.0, 4.0])}');
  print('${bump(null)} ${bump(2)}');
  print(greet(null));
  print(greet('ann'));
  print('${maybe(null, true)} ${maybe(null, false)} ${maybe(3, true)}');
  print(total([1, 5, 2, 0]));
}",
        "2.0 4.0\n8 3\nfilling\nhi WORLD\nhi ANN\n5 null 3\n27\n",
    );
}

/// #755: `this as Animation<double>` in a generic abstract base whose
/// subclasses instantiate it differently: both share the family's record, so
/// the cast checks the runtime type; a sibling instantiation (`Named` is an
/// `Animation<String>`) always throws Dart's cast error.
#[test]
fn dart_this_casts_across_sibling_instantiations_check_at_runtime() {
    assert_flavored_output(
        "dart_sibling_instantiation_casts",
        "dart",
        r"
abstract class Animatable<T> {
  T transform(double t);
  T at(Animation<double> parent) => transform(parent.value);
}

class Doubler extends Animatable<double> {
  @override
  double transform(double t) => t * 2;
}

abstract class Animation<T> {
  const Animation();
  T get value;
  double driveDouble(Animatable<double> child) {
    return child.at(this as Animation<double>);
  }
}

class Fixed extends Animation<double> {
  const Fixed(this.v);
  final double v;
  @override
  double get value => v;
}

class Named extends Animation<String> {
  Named(this.name, this.size);
  final String name;
  final int size;
  @override
  String get value => name;
}

void main() {
  print(Fixed(-1.5).driveDouble(Doubler()));
  print(Fixed(0.0).value + Named('xyz', 3).size);
  print(Fixed(21.0).driveDouble(Doubler()));
  print(Named('a', 1).value);
  try {
    print(Named('b', 2).driveDouble(Doubler()));
  } catch (e) {
    print('$e');
  }
}",
        "-3.0\n3.0\n42.0\na\ntype 'Named' is not a subtype of type 'Animation<double>' in type cast\n",
    );
}

/// #755: a raw target (`x as Anim`) is the family at `dynamic`, so every
/// instantiation passes it, as `x is Anim` already answers; only a sibling
/// instantiation of a closed target throws.
#[test]
fn dart_raw_generic_casts_accept_every_instantiation() {
    assert_flavored_output(
        "dart_raw_generic_casts",
        "dart",
        r"
abstract class Anim<T> {
  final T value;
  Anim(this.value);
}

class DoubleCtrl extends Anim<double> {
  DoubleCtrl(super.value);
}

class TextCtrl extends Anim<String> {
  TextCtrl(super.value);
}

void main() {
  final Anim<double> a = DoubleCtrl(4.5);
  final Anim<String> b = TextCtrl('hi');
  print('${a is Anim} ${b is Anim} ${(a as Anim).runtimeType} ${(b as Anim).runtimeType}');
  print((a as Anim<double>).value + 1.0);
  try {
    print((b as Anim<double>).value);
  } catch (e) {
    print('$e');
  }
}",
        "true true DoubleCtrl TextCtrl\n5.5\ntype 'TextCtrl' is not a subtype of type 'Anim<double>' in type cast\n",
    );
}
