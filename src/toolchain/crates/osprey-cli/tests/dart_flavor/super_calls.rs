use super::assert_dart_project;

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_super_calls"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/base.dart", "lib/mid.dart", "lib/leaf.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/base.dart",
        r"
abstract class Base {
  int count();
  int twice() => count() * 2;
  int thrice() => this.count() * 3;
  static const String labelPrefix = 'base';
  String describe() => labelPrefix;
  String label(String prefix, {String suffix = '!'}) => prefix + describe() + suffix;
}
",
    ),
    (
        "lib/mid.dart",
        r"
import 'base.dart';
class Mid extends Base {
  static const String labelPrefix = 'mid<';
  @override
  int count() => 1;
  @override
  String describe() => labelPrefix + super.describe() + '>';
}
",
    ),
    (
        "lib/leaf.dart",
        r"
import 'base.dart';
import 'mid.dart';
class Leaf extends Mid {
  @override
  int count() => super.count() + 10;
  @override
  String describe() => 'leaf<' + super.describe() + '>';
  @override
  String label(String prefix, {String suffix = '!'}) =>
      super.label('[' + prefix, suffix: suffix + ']');
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'base.dart';
import 'mid.dart';
import 'leaf.dart';

class Tally extends Base {
  int n = 0;
  int calls = 0;
  final int step;
  Tally(this.step);
  @override
  int count() {
    calls = calls + 1;
    this.n += step;
    return n;
  }
  @override
  String describe() => 'tally $calls';
}

abstract class Route {
  const Route(this.path);
  final String path;
  String build(int depth);
  String trail() => '$path:${build(0)}';
}

class Page extends Route {
  const Page(super.path);
  @override
  String build(int depth) => 'page$depth';
}

class Shell extends Route {
  const Shell(super.path, this.pages);
  final List<Route> pages;
  @override
  String build(int depth) => 'shell${pages.length + depth}';
}

class Pushed extends Page {
  const Pushed(super.path, this.extra, [this.note]);
  final int extra;
  final String? note;
  int get doubled => extra * 2;
  String tagged(Pushed other, [String sep = '+']) => '$path$sep${other.path}';
  @override
  String build(int depth) => 'pushed<${super.build(depth + extra)}>';
}

String inspect(Route route) {
  if (route is Shell) {
    return 'shell of ${route.pages.length}';
  }
  if (route is! Pushed) {
    return 'plain ${route.path}';
  }
  return 'pushed +${route.extra} ${route.note ?? 'no note'} ${route.doubled} ${route.tagged(Pushed('/z', 0))} ${route.tagged(route, '=')}';
}

class Box {
  int v = 0;
  void set(int next) {
    v = next;
  }
}

void main() {
  final Base tally = Tally(5);
  final box = Box();
  box.set(4);
  print('${tally.count()} ${tally.twice()} ${tally.count()} ${tally.describe()} ${box.v}');
  final Base leaf = Leaf();
  final Base mid = Mid();
  print('${leaf.count()} ${leaf.twice()} ${leaf.thrice()} ${mid.twice()} ${leaf.describe()} ${mid.describe()}');
  print('${leaf.label('a')} ${leaf.label('b', suffix: '#')} ${mid.label('c')}');
  const int max = 9223372036854775807;
  print('${max + 1} ${max * 2} ${-max - 2}');
  final double nan = 0 / 0;
  print('${1 / 0 > 1e308} ${-1 / 0 < -1e308} ${nan == nan}');
  final List<Route> routes = [Page('/a'), Shell('/b', [Page('/c')]), Pushed('/d', 2)];
  print(routes.map((route) => '${route.build(1)} ${route.trail()}').join(' | '));
  final pushed = Pushed('/e', 3, 'hi');
  print('${routes.map(inspect).join(', ')}; ${inspect(pushed)}; ${pushed.extra} ${(routes[2] as Pushed).extra}');
}
",
    ),
];

/// [FLAVOR-DART-SUBCLASS] [FLAVOR-DART-ARITH] [FLAVOR-DART-CELLS]: a vtable
/// subclass's assigned fields are shared by every closure of its record, and
/// a same-file abstract base dispatches its subclasses' overrides too.
/// [FLAVOR-DART-MEMBER-SLOTS]: a subclass field is read through a receiver
/// declared, narrowed by `is` or cast by `as` to that subclass, and so are
/// its own methods and getters.
#[test]
fn dart_super_and_self_calls_dispatch_like_dart_and_int_arithmetic_wraps(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "osprey_dart_super",
        FILES,
        "5 20 15 tally 3 4\n11 22 33 2 leaf<mid<base>> mid<base>\n[aleaf<mid<base>>!] [bleaf<mid<base>>#] cmid<base>!\n-9223372036854775808 -2 9223372036854775807\ntrue true false\npage1 /a:page0 | shell2 /b:shell1 | pushed<page3> /d:pushed<page2>\nplain /a, shell of 1, pushed +2 no note 4 /d+/z /d=/d; pushed +3 hi 6 /e+/z /e=/e; 3 2\n",
    )
}

const MIXIN_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_mixin_super"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/animation.dart", "lib/eager.dart", "lib/local.dart", "lib/controller.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/animation.dart",
        r"
abstract class Animation {
  String dispose() => 'animation';
  String status();
  String extra();
  String report() => status() + ':' + dispose();
}
",
    ),
    (
        "lib/eager.dart",
        r"
import 'animation.dart';
mixin Eager on Animation {
  @override
  String dispose() => 'eager>' + super.dispose();
  @override
  String status() => 'eager';
}
",
    ),
    (
        "lib/local.dart",
        r"
import 'animation.dart';
mixin Local on Animation {
  @override
  String dispose() => 'local>' + super.dispose();
  String listeners() => 'local listeners';
}
",
    ),
    (
        "lib/controller.dart",
        r"
import 'animation.dart';
import 'eager.dart';
import 'local.dart';
class Controller extends Animation with Eager, Local {
  @override
  String dispose() => 'controller>' + super.dispose();
  @override
  String extra() => listeners() + ' ' + this.status();
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'animation.dart';
import 'controller.dart';

void main() {
  final Animation animation = Controller();
  print('${animation.dispose()} ${animation.status()} ${animation.report()} ${animation.extra()}');
}
",
    ),
];

/// [FLAVOR-DART-SUBCLASS]: `class C extends S with M1, M2` runs as the chain
/// S, M1, M2, C, so `super` in each body reaches the entry before it.
#[test]
fn dart_mixins_linearize_into_the_superclass_chain() -> Result<(), Box<dyn std::error::Error>> {
    let disposed = "controller>local>eager>animation";
    let expected = format!("{disposed} eager eager:{disposed} local listeners eager\n");
    assert_dart_project("osprey_dart_mixin", MIXIN_FILES, &expected)
}

const PLAIN_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_plain_methods"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/shapes.dart", "lib/labels.dart", "lib/main.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/shapes.dart",
        r"
class Square {
  final int side;
  Square(this.side);
  int area() => side * side;
  int get perimeter => side * 4;
  String describe() => 'square ${area()} ${this.area()} $perimeter';
  @override
  bool operator ==(Object other) => other is Square && other.side == side;
  @override
  int get hashCode => side;
}
class Rect {
  final int w;
  final int h;
  Rect(this.w, this.h);
  int area() => w * h;
  int get perimeter => 2 * (w + h);
  String describe() => 'rect ${area()} ${this.perimeter}';
  @override
  bool operator ==(Object other) {
    if (other is! Rect) {
      return false;
    }
    return other.w == w && other.h == h;
  }
  @override
  int get hashCode => w * 31 + h;
}
",
    ),
    (
        "lib/labels.dart",
        r"
class Label {
  final String text;
  Label(this.text);
  String describe() => 'label $text ${size()}';
  int size() => text.length;
  int area() => size() * 2;
}

extension Framed on Label {
  String framed(String edge) => '$edge${this.text}$edge ${this.size()}';
  int get doubled => this.size() * 2;
}

extension Firsts<T> on List<T> {
  T firstOr(T fallback) => this.isEmpty ? fallback : this.first;
}
",
    ),
    (
        "lib/main.dart",
        r"
import 'shapes.dart';
import 'labels.dart';

void main() {
  final s = Square(3);
  final r = Rect(2, 5);
  final l = Label('hey');
  print('${s.area()} ${r.area()} ${l.area()} ${s.perimeter} ${r.perimeter}');
  print(s.describe());
  print(r.describe());
  print(l.describe());
  print('${s == Square(3)} ${s == Square(4)} ${r == Rect(2, 5)} ${r != Rect(5, 2)}');
  print('${s.hashCode} ${r.hashCode}');
  final none = <int>[];
  print('${l.framed('*')} ${l.doubled} ${<int>[7, 8].firstOr(0)} ${none.firstOr(-1)}');
}
",
    ),
];

/// [FLAVOR-DART-METHODS] Instance methods of plain classes belong to their
/// class: two classes in one library, and a third in another, each declare
/// `area`, `describe`, `operator ==` and `hashCode`, and every call reaches
/// its receiver's own method, from outside and from inside the class. An
/// extension in one library, on a class or a generic `List`, is called from
/// another ([FLAVOR-DART-EXTENSIONS]).
#[test]
fn dart_same_named_methods_of_plain_classes_dispatch_by_receiver(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "osprey_dart_plain",
        PLAIN_FILES,
        "9 10 6 12 14\nsquare 9 9 12\nrect 10 14\nlabel hey 3\ntrue false true true\n3 67\n*hey* 3 6 7 -1\n",
    )
}

/// #707: a class applying a mixin with fields takes its fields and methods,
/// with Dart's precedence: own members, the last mixin, earlier mixins, then
/// the superclass. `is` still sees every mixin.
#[test]
fn dart_mixins_with_fields_lend_their_members_to_each_class() {
    super::effect_execution::assert_flavored_output(
        "dart_mixin_fields",
        "dart",
        r"
mixin Indexable { int _i = 0; int get index => _i; void put(int v) { _i = v; } String tag() => 'idx'; }
mixin Named { String name = 'anon'; String tag() => 'named:$name'; void rename(String n) { name = n; } }
class Base { int hits = 0; void hit() { hits++; } String tag() => 'base'; }
class T with Indexable { }
class U with Indexable, Named { String show() => '${tag()} $index'; }
class V extends Base with Named { }
class X extends Base with Indexable { int own = 1; String tag() => 'x$own'; }
void main() {
  final t = T(); t.put(4); print('${t.index} ${t.tag()}');
  final t2 = T(); print('${t2.index} ${t.index}');
  final u = U(); u.put(2); u.rename('u'); print(u.show());
  final v = V(); v.hit(); v.hit(); v.rename('vee'); print('${v.hits} ${v.tag()} ${v.name}');
  final x = X(); x.put(9); x.hit(); x.own = 3; print('${x.index} ${x.hits} ${x.tag()}');
  print('${t is Indexable} ${u is Named} ${v is Base} ${x is Indexable}');
}",
        "4 idx\n0 4\nnamed:u 2\n2 named:vee vee\n9 1 x3\ntrue true true true\n",
    );
}

const REACH_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "reach_tests"
source_roots = ["lib"]
dart_sources = ["lib/palette_lib.dart", "lib/scheme_lib.dart", "lib/roles_lib.dart", "lib/main.dart"]
default_namespace = "reach_tests"
entry = "lib/main.dart"
"#,
    ),
    (
        "lib/palette_lib.dart",
        r"// osprey: namespace=pkg
// osprey: module=PaletteLib

/// A tone.
enum Tone {
  /// Light.
  light,

  /// Dark.
  dark;

  /// Its label.
  String label() => this == Tone.light ? 'L' : 'D';
}

/// A palette.
class Palette {
  /// Its base.
  final int base;

  /// A palette from [base].
  const Palette(this.base);

  /// The color at [tone].
  int at(int tone) => base + tone;

  /// Twice [at].
  int twice(int tone) => at(tone) * 2;
}

/// A counter.
class Counter {
  /// Its count.
  int count = 0;

  /// Add one.
  void bump() {
    count++;
  }
}
",
    ),
    (
        "lib/scheme_lib.dart",
        r"// osprey: namespace=pkg
// osprey: module=SchemeLib

import 'palette_lib.dart';

/// A scheme.
class Scheme {
  /// Its palette.
  final Palette palette;

  /// Its tone.
  final Tone tone;

  /// Its counter.
  final Counter counter;

  /// A scheme from its parts.
  const Scheme(this.palette, this.tone, this.counter);

  /// The palette's color at 1, called within the palette's importer.
  int first() => palette.at(1);
}
",
    ),
    (
        "lib/roles_lib.dart",
        r"// osprey: namespace=pkg
// osprey: module=RolesLib

import 'scheme_lib.dart';

/// Every role of [s], through members whose library this file does not import.
String roles(Scheme s) {
  s.counter.bump();
  s.counter.bump();
  return '${s.palette.at(40)} ${s.palette.twice(3)} ${s.tone.label()} ${s.counter.count} ${s.first()}';
}
",
    ),
    (
        "lib/main.dart",
        r"import 'package:pkg/palette_lib.dart';
import 'package:pkg/scheme_lib.dart';
import 'package:pkg/roles_lib.dart';

void main() {
  print(roles(Scheme(Palette(2), Tone.dark, Counter())));
  print(roles(Scheme(Palette(-5), Tone.light, Counter())));
}
",
    ),
];

/// #734: Dart calls a method on any value it holds, whether or not the file
/// imports the library declaring its class; the lowering imports the
/// declaring module's function for it.
#[test]
fn dart_methods_of_classes_from_unimported_libraries_resolve(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "dart_unimported_methods",
        REACH_FILES,
        "42 10 D 2 3\n35 -4 L 2 -4\n",
    )
}
