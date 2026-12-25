//! In-place writes whose argument writes the same collection
//! ([FLAVOR-DART-COLLECTION-WRITES]).
use super::{assert_flavored_output, refused_errors};

/// A field, a top-level variable and a local a closure writes.
const ORDER_SOURCE: &str = r"
class Log {
  List<int> items = [];
  Map<String, int> by = {};
  int note(int n) {
    items.add(n);
    by['n$n'] = n;
    return n * 2;
  }
  void go() {
    items.add(note(3));
    by['go'] = note(4);
    items[0] = note(5);
  }
}

var top = <int>[];
int topNote(int n) {
  top.add(n);
  return n * 2;
}

void main() {
  final l = Log();
  l.go();
  print('${l.items} ${l.by.length}');
  l.items.add(l.note(7));
  print(l.items);
  top.add(topNote(1));
  top[0] = topNote(2);
  print(top);
  var m = <String, int>{};
  int put(int n) {
    m['p$n'] = n;
    return n;
  }
  m['a'] = put(1);
  m.addAll({'b': put(2)});
  print(m.length);
  var xs = <int>[1, 2];
  int push(int n) {
    xs.add(n);
    return n * 2;
  }
  xs[0] = push(3);
  xs[1] += push(4);
  xs.addAll([push(5), push(6)]);
  print(xs);
}";

/// The argument runs first, so what it adds itself is kept (#898).
#[test]
fn an_in_place_write_keeps_what_its_argument_wrote() {
    assert_flavored_output(
        "dart_write_order",
        "dart",
        ORDER_SOURCE,
        "[10, 6, 4, 5] 4\n[10, 6, 4, 5, 7, 14]\n[4, 2, 2]\n4\n[6, 10, 3, 4, 5, 6, 10, 12]\n",
    );
}

const BUILDING_SOURCE: &str = r"
var ps = <P>[];
var rs = <R>[];

class P {
  final int n;
  P(this.n) {
    if (n > 0) ps.add(P(0));
  }
}

class R {
  final int n;
  R(this.n);
}

void main() {
  ps.add(P(1));
  print(ps.map((p) => p.n).toList());
  ps[0] = P(2);
  print(ps.map((p) => p.n).toList());
  rs.add(R(3));
  print(rs.length);
}";

/// A constructor whose body writes the collection runs first too.
#[test]
fn an_in_place_write_keeps_what_a_constructor_wrote() {
    assert_flavored_output(
        "dart_write_building",
        "dart",
        BUILDING_SOURCE,
        "[0, 1]\n[2, 1, 0]\n1\n",
    );
}

/// An error in the argument reads as if the argument stood in the statement:
/// at the column the source has, without the name of the generated local.
#[test]
fn an_error_in_an_argument_points_at_the_statement() -> std::io::Result<()> {
    let said = refused_errors(
        "write_errors",
        r"List<int> xs = [];
String g() => 'a';
void main() {
  xs.add(g());
  xs.add(missing(3));
  final all = [1];
  all[missing(4)] = 2;
  for (final x in missing(5)) {
    print(x);
  }
  var i = 0;
  if (xs.isEmpty && missing(i++)) {}
  print(xs);
}
",
    )?;
    for expected in [
        "4:2: The types `int` and `string` do not match.",
        "5:2: `missing` is not defined here.",
        "7:2: `missing` is not defined here.",
        "8:2: `missing` is not defined here.",
        "12:17: `missing` is not defined here.",
    ] {
        assert!(said.contains(expected), "{expected} in {said}");
    }
    assert!(!said.contains("__dart#"), "{said}");
    Ok(())
}

const OPERAND_ORDER: &str = r"
class Box {
  int n = 1;
  int bump() {
    n += 10;
    return n;
  }
}

int show(int a, int b) => a * 100 + b;

void main() {
  var a = 5;
  print(show(--a, --a));
  print((a = 4) < (a = 5));
  print('$a ${a++ + a} ${a-- * a}');
  final box = Box();
  final left = box.n + box.bump();
  final right = box.bump() + box.n;
  print('$left $right');
  final xs = [1, 2, 3];
  var i = 0;
  print('${xs[i++] * 10 + xs[i++]} $i');
  xs[i] = i + (i = 0);
  print('$xs $i');
  final pair = [a = 8, a + 1, a = 2, a];
  print(pair);
  print({'k': a = 3, 'l': a * 2}['l']);
}
";

/// Operands run left to right, also around an assignment.
#[test]
fn operand_order_run_as_in_dart() {
    assert_flavored_output(
        "dart_operand_order",
        "dart",
        OPERAND_ORDER,
        concat!(
            "403\n",
            "true\n",
            "5 11 30\n",
            "12 42\n",
            "12 2\n",
            "[1, 2, 2] 0\n",
            "[8, 9, 2, 2]\n",
            "6\n",
        ),
    );
}
