//! The values fields are declared with run before the constructor's own, and
//! where they are written ([FLAVOR-DART-SUPER-VALUES]). The expected output is
//! Dart SDK 3.14.3's (`dart run`).
use super::effect_execution::assert_flavored_output;

const ORDER: &str = r"
int calls = 0;
int next() => ++calls;
class Pair {
  final int first = next();
  final int second;
  Pair() : second = next();
}
abstract class Base {
  final int a = next();
  final int b;
  Base() : b = next();
}
class Leaf extends Base {
  final int x = next();
  final int y;
  Leaf() : y = next();
}
abstract class Counted {
  int n = next();
  Counted();
  Counted.from(this.n);
}
class Given extends Counted {
  Given() : super.from(50);
}
void main() {
  final pair = Pair();
  print('${pair.first} ${pair.second}');
  final leaf = Leaf();
  print('${leaf.x} ${leaf.y} ${leaf.a} ${leaf.b}');
  print('${Given().n} $calls');
}
";

const ORDER_PRINTS: &str = "\
1 2
3 4 5 6
50 7
";

const PASSED: &str = r"
class Ids {
  static int last = 0;
  static int next() {
    last = last + 1;
    return last;
  }
}
abstract class Node {
  final int id = Ids.next();
  final String name;
  final int k;
  Node(String n, this.k) : name = '$n#${Ids.next()}';
}
class Leaf extends Node {
  final int v = Ids.next();
  Leaf(int x) : super('leaf', x + Ids.next());
}
void main() {
  final a = Leaf(1);
  final b = Leaf(2);
  print('${a.v} ${a.k} ${a.id} ${a.name}');
  print('${b.v} ${b.k} ${b.id} ${b.name}');
}
";

const PASSED_PRINTS: &str = "\
1 3 3 leaf#4
5 8 7 leaf#8
";

const SHADOWED: &str = r"
const pad = 5;
abstract class Base {
  final int v = pad * 2;
  final int w;
  Base(int x) : w = x + pad;
}
class Leaf extends Base {
  Leaf(int x) : super(x + 1);
}
class Plain {
  final int v = pad * 2;
}
void main() {
  final pad = 900;
  final leaf = Leaf(1);
  print('${leaf.v} ${leaf.w} ${Plain().v} $pad');
}
";

const SHADOWED_PRINTS: &str = "\
10 7 10 900
";

/// A class gives its own fields their values before those above it.
#[test]
fn declared_values_run_before_the_constructor() {
    assert_flavored_output("dart_declared_order", "dart", ORDER, ORDER_PRINTS);
}

/// What `super(...)` passes runs before the values declared above.
#[test]
fn passed_values_run_before_the_values_above() {
    assert_flavored_output("dart_declared_passed", "dart", PASSED, PASSED_PRINTS);
}

/// A name in a declared value is the file's, not a local where the object is made.
#[test]
fn a_declared_value_reads_the_names_of_its_class() {
    assert_flavored_output("dart_declared_names", "dart", SHADOWED, SHADOWED_PRINTS);
}
