//! `on` over classes only the run can tell apart, and the errors `dart:core`
//! builds by name ([FLAVOR-DART-THROW], #890).
use super::assert_flavored_output;

const THROWN_FAMILIES: &str = r"
class Mut implements Exception {
  int n = 0;
  Mut(this.n);
  void up() {
    n++;
  }

  String toString() => 'Mut $n';
}

class Mut2 implements Exception {
  int m = 0;
  Mut2(this.m);
  void up() {
    m++;
  }
}

class MutErr extends Error {
  int m = 0;
  MutErr(this.m);
}

abstract class Shape implements Exception {
  String name();
  String toString() => 'shape ${name()}';
}

class Sq extends Shape {
  String name() => 'sq';
}

class Ci extends Shape {
  String name() => 'ci';
}

abstract class Oops extends Error {
  int code();
}

class Oa extends Oops {
  int code() => 7;
}

class Flat implements Exception {
  final int n;
  Flat(this.n);
}

void raise(int k) {
  if (k == 0) throw Mut(1);
  if (k == 1) throw Mut2(2);
  if (k == 2) throw MutErr(3);
  if (k == 3) throw Sq();
  if (k == 4) throw Ci();
  if (k == 5) throw Oa();
  if (k == 6) throw Flat(6);
  if (k == 7) throw StateError('s');
  if (k == 8) {
    final m = Mut(8);
    m.up();
    throw m;
  }
  throw 'text';
}

String a(int k) {
  try {
    raise(k);
  } on Mut2 catch (e) {
    return 'mut2 ${e.m}';
  } on Mut catch (e) {
    e.up();
    return 'mut ${e.n} $e';
  } on Sq catch (e) {
    return 'sq ${e.name()} $e';
  } on Shape catch (e) {
    return 'shape ${e.name()} $e';
  } on Exception catch (e) {
    return 'exception $e';
  } on Error catch (e) {
    return 'error $e';
  } catch (e) {
    return 'other $e';
  }
  return 'none';
}

String b(int k) {
  try {
    raise(k);
  } on Error catch (e) {
    return 'error $e';
  } on Exception catch (e) {
    return 'exception $e';
  } catch (e) {
    return 'other $e';
  }
  return 'none';
}

void main() {
  for (var i = 0; i < 10; i++) {
    print('$i ${a(i)} / ${b(i)}');
  }
}
";

/// Members of one hierarchy, and mutable classes with the same fields.
#[test]
fn thrown_families_run_as_in_dart() {
    assert_flavored_output(
        "dart_thrown_families",
        "dart",
        THROWN_FAMILIES,
        concat!(
            "0 mut 2 Mut 2 / exception Mut 1\n",
            "1 mut2 2 / exception Instance of 'Mut2'\n",
            "2 error Instance of 'MutErr' / error Instance of 'MutErr'\n",
            "3 sq sq shape sq / exception shape sq\n",
            "4 shape ci shape ci / exception shape ci\n",
            "5 error Instance of 'Oa' / error Instance of 'Oa'\n",
            "6 exception Instance of 'Flat' / exception Instance of 'Flat'\n",
            "7 error Bad state: s / error Bad state: s\n",
            "8 mut 10 Mut 10 / exception Mut 9\n",
            "9 other text / other text\n",
        ),
    );
}

const ERROR_FACTORIES: &str = r"
class Thing {
  final int n;
  Thing(this.n);
  String toString() => 'Thing $n';
}

int seen = 0;
int next(int v) {
  seen++;
  return v;
}

int span(int start, int? end, int length) =>
    RangeError.checkValidRange(start, end, length);
String said(void Function() run) {
  try {
    run();
  } on RangeError catch (e) {
    return 'range: $e / ${e.message}';
  } on ArgumentError catch (e) {
    return 'argument: $e / ${e.message}';
  }
  return 'nothing';
}

void main() {
  String? name;
  print(
    said(() {
      throw ArgumentError.value(5, 'count', 'must be even');
    }),
  );
  print(
    said(() {
      throw ArgumentError.value('x', 'text');
    }).split(' / ').first,
  );
  print(
    said(() {
      throw ArgumentError.value(1.5);
    }).substring(0, 30),
  );
  print(
    said(() {
      throw ArgumentError.value(Thing(3), 'thing', 'is odd');
    }),
  );
  print(
    said(() {
      throw ArgumentError.value(null, 'gone', 'is null');
    }),
  );
  print(
    said(() {
      throw ArgumentError.value(true, name, 'no name');
    }),
  );
  print(
    said(() {
      throw ArgumentError.notNull('key');
    }),
  );
  print(
    said(() {
      throw RangeError.value(9);
    }),
  );
  print(
    said(() {
      throw RangeError.value(9, 'at', 'too far');
    }),
  );
  print(
    said(() {
      throw RangeError.range(9, 0, 5);
    }),
  );
  print(
    said(() {
      throw RangeError.range(9, 0, null, 'low');
    }),
  );
  print(
    said(() {
      throw RangeError.range(9, null, 5, 'high');
    }),
  );
  print(
    said(() {
      throw RangeError.range(9, 5, 5, 'one', 'Wrong');
    }),
  );
  print(
    said(() {
      throw RangeError.range(9, 5, 1);
    }),
  );
  print(
    said(() {
      throw RangeError.index(9, [1, 2], 'i');
    }).split(' / ').first,
  );
  print(
    said(() {
      throw RangeError.index(-1, [1, 2]);
    }).split(' / ').first,
  );
  print(
    said(() {
      RangeError.checkNotNegative(-4, 'length');
    }),
  );
  print(
    said(() {
      RangeError.checkNotNegative(4, 'length');
    }),
  );
  print(RangeError.checkNotNegative(next(7)));
  print(
    said(() {
      span(0, 3, 2);
    }),
  );
  print(
    said(() {
      span(2, 1, 3);
    }),
  );
  print(
    said(() {
      span(4, null, 3);
    }),
  );
  print(
    said(() {
      span(-1, null, 3);
    }),
  );
  print(
    '${span(1, 2, 3)} ${span(1, null, 3)} ${RangeError.checkValidRange(0, next(2), 2)}',
  );
  print(
    said(() {
      RangeError.checkValidIndex(3, [1, 2, 3], 'spot');
    }).split(' / ').first,
  );
  print(RangeError.checkValidIndex(1, [1, 2, 3]));
  print(seen);
}
";

/// `ArgumentError.value`, `RangeError.range` and `RangeError.index` say what
/// Dart says, and the `RangeError` checks throw.
#[test]
fn error_factories_run_as_in_dart() {
    assert_flavored_output(
        "dart_error_factories",
        "dart",
        ERROR_FACTORIES,
        concat!(
            "argument: Invalid argument (count): must be even: 5 / must be even\n",
            "argument: Invalid argument (text): \"x\"\n",
            "argument: Invalid argument: 1.\n",
            "argument: Invalid argument (thing): is odd: Instance of 'Thing' / is odd\n",
            "argument: Invalid argument (gone): is null: null / is null\n",
            "argument: Invalid argument: no name: true / no name\n",
            "argument: Invalid argument(s) (key): Must not be null / Must not be null\n",
            "range: RangeError: Value not in range: 9 / Value not in range\n",
            "range: RangeError (at): too far: 9 / too far\n",
            "range: RangeError: Invalid value: Not in inclusive range 0..5: 9 / Invalid value\n",
            "range: RangeError (low): Invalid value: Not greater than or equal to 0: 9 / Invalid value\n",
            "range: RangeError (high): Invalid value: Not less than or equal to 5: 9 / Invalid value\n",
            "range: RangeError (one): Wrong: Only valid value is 5: 9 / Wrong\n",
            "range: RangeError: Invalid value: Valid value range is empty: 9 / Invalid value\n",
            "range: RangeError (i): Index out of range: index should be less than 2: 9\n",
            "range: RangeError: Index out of range: index must not be negative: -1\n",
            "range: RangeError (length): Invalid value: Not greater than or equal to 0: -4 / Invalid value\n",
            "nothing\n",
            "7\n",
            "range: RangeError (end): Invalid value: Not in inclusive range 0..2: 3 / Invalid value\n",
            "range: RangeError (end): Invalid value: Not in inclusive range 2..3: 1 / Invalid value\n",
            "range: RangeError (start): Invalid value: Not in inclusive range 0..3: 4 / Invalid value\n",
            "range: RangeError (start): Invalid value: Not in inclusive range 0..3: -1 / Invalid value\n",
            "2 3 2\n",
            "range: RangeError (spot): Index out of range: index should be less than 3: 3\n",
            "1\n",
            "2\n",
        ),
    );
}
