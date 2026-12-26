//! An arrow closure that assigns, where its result is discarded
//! ([FLAVOR-DART-VOID-ARROW]): `(x) => total = total + x` passed to `forEach`
//! or to a `void` callback is the statement `total = total + x;`.
use super::assert_flavored_output;

/// A local, a compound write, a map's `forEach`, an index, a named `void`
/// callback parameter, a `void` callback field, a field of a mutable class and
/// a postfix update, each as an arrow body. The last case returns what it
/// assigns, because its function type gives an `int` back.
#[test]
fn an_arrow_closure_that_assigns_runs_as_a_statement_where_its_result_is_discarded() {
    assert_flavored_output(
        "dart_void_arrow_callbacks",
        "dart",
        SOURCE,
        "3\n6\n50\n[0, 2, 4]\n9\n7\n3\n2\n2\n",
    );
}

const SOURCE: &str = r"class Tally {
  int held = 0;
}

class Holder {
  final void Function(int) onSet;
  const Holder(this.onSet);
}

void each(List<int> xs, void Function(int) f) {
  for (final x in xs) {
    f(x);
  }
}

int Function() counter() {
  var n = 0;
  return () => n = n + 1;
}

void main() {
  var calls = 0;
  [1, 2, 3].forEach((int _) => calls = calls + 1);
  print(calls);
  var total = 0;
  [1, 2, 3].forEach((int x) => total += x);
  print(total);
  var last = 0;
  <int, int>{1: 10, 2: 20}.forEach((int k, int v) => last = last + k * v);
  print(last);
  final seen = <int>[0, 0, 0];
  [0, 1, 2].forEach((int i) => seen[i] = i * 2);
  print(seen);
  var named = 0;
  each([4, 5], (int x) => named = named + x);
  print(named);
  final holder = Holder((int v) => named = v);
  holder.onSet(7);
  print(named);
  final tally = Tally();
  [1, 2].forEach((int x) => tally.held = tally.held + x);
  print(tally.held);
  var ticks = 0;
  [1, 2].forEach((int _) => ticks++);
  print(ticks);
  final next = counter();
  next();
  print(next());
}
";
