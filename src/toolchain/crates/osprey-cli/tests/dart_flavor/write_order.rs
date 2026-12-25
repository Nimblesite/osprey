//! In-place writes whose argument writes the same collection
//! ([FLAVOR-DART-COLLECTION-WRITES]).
use super::effect_execution::assert_flavored_output;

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
