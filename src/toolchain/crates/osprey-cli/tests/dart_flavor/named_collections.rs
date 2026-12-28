//! A collection is one object wherever a statement names it
//! ([FLAVOR-DART-COLLECTION-WRITES]).
use super::assert_flavored_output;

const NAMED_LAST: &str = r"
final top = [3, 1, 2];
List<int> get sorted => top.toList()..sort();
int pop() => top.removeLast();
int both(List<int> xs, int last) => xs.length * 10 + last;

class Stack {
  final List<int> items = [1, 2, 3, 4];
  int pop() => items.removeLast();
  void show() {
    print('$items ${pop()} ${this.items}');
  }
}

void main() {
  final xs = [1, 2, 3];
  print('$xs ${xs.removeLast()} $xs ${xs.length}');
  print(both(xs, xs.removeLast()));
  xs.addAll([5, 6]);
  int drop() => xs.removeAt(0);
  print('$xs ${drop()} ${xs.length} ${drop()}');
  print('${xs.length} ${drop()} ${xs.length}');
  print('$sorted ${pop()} $sorted $top');
  final s = Stack();
  print('${s.items} ${s.items.removeLast()} ${s.items}');
  s.show();
  var ys = [1, 2];
  print('$ys ${ys = [4]} $ys');
  final zs = [4, 5, 6];
  print('${zs.indexOf(zs.removeLast())} ${zs.contains(zs.removeAt(0))} $zs');
}
";

/// What changes a collection runs before the text that shows it is made.
#[test]
fn named_last_run_as_in_dart() {
    assert_flavored_output(
        "dart_named_last",
        "dart",
        NAMED_LAST,
        concat!(
            "[1, 2] 3 [1, 2] 2\n",
            "12\n",
            "[6] 1 2 5\n",
            "1 6 0\n",
            "[1, 2, 3] 2 [1, 3] [3, 1]\n",
            "[1, 2, 3] 4 [1, 2, 3]\n",
            "[1, 2] 3 [1, 2]\n",
            "[1, 2] [4] [4]\n",
            "-1 false [5]\n",
        ),
    );
}

const STATE_FIELDS: &str = r"
class Panel {
  int count = 0;
  final List<String> log = [];
  final Map<String, int> seen = {};
  List<int> marks = [];
  void run(void Function() change) {
    change();
  }

  void press(String name) {
    run(() {
      this.count += 1;
      this.log.insert(0, name);
      seen[name] = (seen[name] ?? 0) + this.count;
      marks = [...marks, count];
      marks.add(-count);
    });
  }
}

void main() {
  final p = Panel();
  p.press('a');
  p.press('b');
  p.press('a');
  print('${p.count} ${p.log} ${p.seen['a']} ${p.seen['b']} ${p.marks}');
}
";

/// A closure passed to a method writes the fields of `this`.
#[test]
fn state_fields_run_as_in_dart() {
    assert_flavored_output(
        "dart_state_fields",
        "dart",
        STATE_FIELDS,
        "3 [a, b, a] 4 2 [1, -1, 2, -2, 3, -3]\n",
    );
}
