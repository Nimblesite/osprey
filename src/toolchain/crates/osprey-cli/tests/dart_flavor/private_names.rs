//! A name that starts with `_` belongs to its library
//! ([FLAVOR-DART-PRIVATE-NAMES]): a class from another file read the `_k` of the
//! file that extends it. The expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_dart_project;

const CONFIG: &str = r#"[project]
name = "private_names"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/base.dart", "lib/main.dart"]
[modules]
allow_wildcard_imports = true
"#;

/// `base` and the `main` that imports it.
fn prints(
    name: &str,
    [base, main]: [&str; 2],
    expected: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let files = [
        ("osprey.toml", CONFIG),
        ("lib/base.dart", base),
        ("lib/main.dart", main),
    ];
    assert_dart_project(name, &files, expected)
}

const VALUES: [&str; 2] = [
    r"
const _k = 5;
int g(int x) => x + 1;

abstract class A {
  final int v = _k * 2;
  final int w;
  A(int x) : w = x;
}

class B extends A {
  B(int x) : super(x + 1);
}

class P {
  final int v = _k * 2;
  final int w;
  P(int x) : w = x + _k;
}

abstract class Q {
  final int v = _k;
}

class R extends Q {
  final int z = _k + 1;
}
",
    r"
import 'base.dart';

const _k = 900;
void main() {
  final b = B(1);
  print('${b.v} ${b.w}');
  final p = P(1);
  print('${p.v} ${p.w}');
  final r = R();
  print('${r.v} ${r.z}');
  print(_k);
}
",
];

const BODIES: [&str; 2] = [
    r"
const _k = 5;
int _n() => 8;

mixin M {
  int mm() => _k * 2;
  int m2() => _n();
}

class C {
  int cc() => _k + 1;
  int c2() => _n();
}

abstract class A {
  int aa() => _k + 2;
  int a2();
}

class S {
  static int s() => _k;
  int t = 0;
  int tt() {
    t += _k;
    return t;
  }
}
",
    r"
import 'base.dart';

const _k = 900;
int _n() => 100;

class P with M {}

class D extends C {}

class E extends A {
  int a2() => _n();
}

class F extends S {}

void main() {
  final p = P();
  print('${p.mm()} ${p.m2()}');
  final d = D();
  print('${d.cc()} ${d.c2()}');
  final e = E();
  print('${e.aa()} ${e.a2()}');
  final f = F();
  print('${f.tt()} ${S.s()}');
}
",
];

const MIXED: [&str; 2] = [
    r"
const _k = 5;
int _n() => 8;

mixin M {
  final int m = _k * 2;
  final int m2 = _n();
}

class C {
  final int c = _k + 1;
  final int c2 = _n();
  int all() => c + c2;
}

class G<T> {
  final List<T> xs = <T>[];
  final int g = _k;
  final T v;
  G(this.v);
}
",
    r"
import 'base.dart';

const _k = 900;
int _n() => 100;

class P with M {
  final int p = _k;
}

class D extends C {
  final int d = _k;
}

void main() {
  final p = P();
  print('${p.m} ${p.m2} ${p.p}');
  final d = D();
  print('${d.c} ${d.c2} ${d.d} ${d.all()}');
  final g = G<int>(3);
  print('${g.g} ${g.xs} ${g.v} ${C().c2}');
}
",
];

const MEMBERS: [&str; 2] = [
    r"
abstract class A {
  final int _count = 1;
  int _bump() => _count + 1;
  int up() => _bump();
  String _tag;
  A(this._tag);
  String tag() => '$_tag/${_tag.length}';
}

class C {
  int _x = 5;
  int _y() => 6;
  int get x => _x + _y();
}

mixin M {
  int _m() => 7;
  int m() => _m();
}

class L {
  final String? _label;
  final int n;
  L({this._label, this.n = 2});
  String show() => '$_label $n';
}
",
    r#"
import 'base.dart';

class B extends A {
  final int _count = 100;
  int _bump() => 1000;
  final String _tag = 'mine';
  B() : super('base');
  int own() => _count + _bump();
  String mine() => '$_tag ${"<${_tag}>"}';
}

class D extends C {
  int _x = 50;
  int _y() => 60;
  int own() => _x + _y();
}

class P with M {
  int _m() => 70;
  int own() => _m();
}

void main() {
  final b = B();
  print('${b.up()} ${b.own()} ${b.tag()} ${b.mine()}');
  final d = D();
  print('${d.x} ${d.own()}');
  final p = P();
  print('${p.m()} ${p.own()}');
}
"#,
];

/// A declared value and an initializer read the `_k` of the file they are in.
#[test]
fn declared_values_read_their_own_library() -> Result<(), Box<dyn std::error::Error>> {
    prints(
        "dart_private_values",
        VALUES,
        "\
10 2
10 6
5 6
900
",
    )
}

/// So does the body of a method that another library inherits or mixes in.
#[test]
fn inherited_bodies_read_their_own_library() -> Result<(), Box<dyn std::error::Error>> {
    prints(
        "dart_private_bodies",
        BODIES,
        "\
10 8
6 8
7 100
5 5
",
    )
}

/// And the value of a field that comes from another library's class or mixin.
#[test]
fn fields_from_another_library_read_its_names() -> Result<(), Box<dyn std::error::Error>> {
    prints(
        "dart_private_fields",
        MIXED,
        "\
10 8 900
6 8 900 14
5 [] 3 8
",
    )
}

/// A private member is its library's: a subclass elsewhere may have its own.
#[test]
fn private_members_of_two_libraries_are_two_members() -> Result<(), Box<dyn std::error::Error>> {
    prints(
        "dart_private_members",
        MEMBERS,
        "\
2 1100 base/4 mine <mine>
11 110
7 70
",
    )
}
