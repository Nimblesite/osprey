//! A function-typed field named like a core method ([FLAVOR-DART-FIELD-CALL]):
//! `this.add(v)`, `ops.clear()` and `ops.cancel()` call what the field holds;
//! they are not the `List`, `Timer` or `Stream` method of that name.
use super::assert_flavored_output;

/// Ten colliding names on a `const` class, each called through `this`, bare
/// and from outside; then a mutable class whose `add` field sits beside a real
/// `List` field that `this.items.add(v)` and `this.items.clear()` still write,
/// and a class whose own methods are named `add` and `clear`.
#[test]
fn a_function_field_named_like_a_core_method_is_called_as_the_field() {
    assert_flavored_output(
        "dart_field_core_names",
        "dart",
        SOURCE,
        "13\n15\ncleared\ncancelled\nheard 3\ndone 3\n-3\n7\n\
         cleared\ncancelled\nheard 4\ndone 4\n-4\n7\n\
         2\n4\n3\n4\ncleared\ncancelled\nheard 5\ndone 6\n-7\n7\n\
         added 1\nadded 2\n[1, 2] 2\n[]\n\
         2\n12\n0\n0\n",
    );
}

const SOURCE: &str = r"class Ops {
  final int Function(int) add;
  final int Function(int) map;
  final int Function(int) where;
  final int Function(int) insert;
  final void Function() clear;
  final void Function() cancel;
  final void Function(int) listen;
  final void Function(int) complete;
  final int Function(int) compareTo;
  final int Function() toList;
  const Ops(this.add, this.map, this.where, this.insert, this.clear,
      this.cancel, this.listen, this.complete, this.compareTo, this.toList);

  int viaThis(int v) => this.add(this.map(this.where(this.insert(v))));
  int bare(int v) => add(map(where(insert(v))));

  void fireThis(int v) {
    this.clear();
    this.cancel();
    this.listen(v);
    this.complete(v);
    print(this.compareTo(v));
    print(this.toList());
  }

  void fireBare(int v) {
    clear();
    cancel();
    listen(v);
    complete(v);
    print(compareTo(v));
    print(toList());
  }
}

class Log {
  int count = 0;
  final List<int> items = [];
  final void Function(int) add;
  Log(this.add);

  void push(int v) {
    this.items.add(v);
    items.add(v + 1);
    this.add(v);
    add(v + 1);
    count = this.items.length;
  }

  void wipe() {
    this.items.clear();
  }
}

class Bag {
  int total = 0;

  void add(int v) {
    total = total + v;
  }

  void clear() {
    total = 0;
  }

  void twice(int v) {
    this.add(v);
    add(v);
  }

  void reset() {
    this.clear();
  }
}

int _inc(int v) => v + 1;
int _dbl(int v) => v * 2;
int _same(int v) => v;
int _next(int v) => v + 2;
int _negate(int v) => 0 - v;
int _seven() => 7;

void _cleared() {
  print('cleared');
}

void _cancelled() {
  print('cancelled');
}

void _heard(int v) {
  print('heard $v');
}

void _done(int v) {
  print('done $v');
}

void _added(int v) {
  print('added $v');
}

void main() {
  const ops =
      Ops(_inc, _dbl, _same, _next, _cleared, _cancelled, _heard, _done, _negate, _seven);
  print(ops.viaThis(4));
  print(ops.bare(5));
  ops.fireThis(3);
  ops.fireBare(4);
  print(ops.add(1));
  print(ops.map(2));
  print(ops.where(3));
  print(ops.insert(2));
  ops.clear();
  ops.cancel();
  ops.listen(5);
  ops.complete(6);
  print(ops.compareTo(7));
  print(ops.toList());
  final log = Log(_added);
  log.push(1);
  print('${log.items} ${log.count}');
  log.wipe();
  print(log.items);
  final bag = Bag();
  bag.add(2);
  print(bag.total);
  bag.twice(5);
  print(bag.total);
  bag.reset();
  print(bag.total);
  bag.add(1);
  bag.clear();
  print(bag.total);
}
";
