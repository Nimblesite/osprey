//! What a `T?` prints ([FLAVOR-DART-SHOW], #902).
use super::assert_flavored_output;

const NULLABLE_TEXT: &str = r"
enum Shade { light, dark }

class Node {
  final int n;
  final Node? next;
  final String label;
  Node(this.n, [this.next, this.label = 'abc']);
  int twice() => n * 2;
  @override
  String toString() => 'Node $n';
}

class Holder {
  Node? node;
  Shade? shade;
  List<String>? words;
  Map<int, List<String>> names = {1: ['a']};
}

int? positive(int x) => x > 0 ? x : null;

void main() {
  final h = Holder();
  print('${h.node} ${h.shade} ${h.words} ${h.names[1]} ${h.names[2]}');
  h.node = Node(1, Node(2));
  h.shade = Shade.dark;
  h.words = ['x', 'y'];
  print('${h.node} ${h.shade} ${h.words}');
  print(h.node);
  print(h.words);
  print('${h.node?.next?.n} ${h.node?.next?.next?.n} ${h.node?.next?.twice()}');
  print('${h.node?.next?.next?.twice()} ${h.node?.label.length}');
  print('${h.words?.first} ${h.words?.last} ${h.words?.length} ${h.words?.join('-')}');
  final m = <String, List<String>>{'a': ['x']};
  print('${m['a']?.first} ${m['b']?.first} ${m['a']?.single}');
  final first = m['a']?.first;
  print(first);
  print(m['a']?.isEmpty);
  final xs = [1, 2];
  print(xs.where((x) => x > 5).firstOrNull);
  print('${xs.firstOrNull} ${xs.lastOrNull} ${xs.singleOrNull}');
  print([positive(1), positive(-1)]);
  String? s;
  print('${s?.length} ${s?.toUpperCase()}');
}
";

/// A value prints by its own type and a missing one as `null`, also at the
/// end of a `?.` chain.
#[test]
fn nullable_text_run_as_in_dart() {
    assert_flavored_output(
        "dart_nullable_text",
        "dart",
        NULLABLE_TEXT,
        concat!(
            "null null null [a] null\n",
            "Node 1 Shade.dark [x, y]\n",
            "Node 1\n",
            "[x, y]\n",
            "2 null 4\n",
            "null 3\n",
            "x y 2 x-y\n",
            "x null x\n",
            "x\n",
            "false\n",
            "null\n",
            "1 2 null\n",
            "[1, null]\n",
            "null null\n",
        ),
    );
}

const LOCAL_NULLABLE: &str = r"
void main() {
  final seen = <int>[];
  int? r(int n) => n > 1 ? n : null;
  String? s(bool b) {
    if (b) return 'text';
    return null;
  }
  print(r(1));
  print(r(2));
  print('${s(false)} ${s(true)}');
  final a = r(1);
  print('$a ${r(5)! + 1} ${r(0) ?? 7}');
  void note(int? n) {
    if (n != null) seen.add(n);
  }
  note(r(3));
  note(r(1));
  print(seen);
}
";

/// A local function keeps the `T?` it declares.
#[test]
fn local_nullable_run_as_in_dart() {
    assert_flavored_output(
        "dart_local_nullable",
        "dart",
        LOCAL_NULLABLE,
        concat!("null\n", "2\n", "null text\n", "null 6 7\n", "[3]\n",),
    );
}
