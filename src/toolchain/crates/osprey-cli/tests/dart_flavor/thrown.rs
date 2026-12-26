//! What a `catch` knows of the object a `throw` carried ([FLAVOR-DART-THROW], #890).
use super::assert_flavored_output;

const THROWN_TEXT: &str = r"
class Refused implements Exception {
  final String reason;
  Refused(this.reason);
}

class Told implements Exception {
  final String reason;
  Told(this.reason);
  @override
  String toString() => 'Told: $reason';
}

class Plain {
  final int n;
  Plain(this.n);
}

class Said {
  final int n;
  Said(this.n);
  String toString() => 'Said $n';
}

enum Code { low, high }

void t(int k) {
  if (k == 0) throw Refused('a');
  if (k == 1) throw Told('b');
  if (k == 2) throw Plain(3);
  if (k == 3) throw Said(4);
  if (k == 4) throw Code.high;
  if (k == 5) throw 7;
  if (k == 6) throw [1, 2];
  if (k == 7) throw 'text';
  if (k == 8) throw StateError('bad');
  if (k == 9) throw 1.0;
  if (k == 10) throw Exception('ex');
  if (k == 11) throw ArgumentError('arg');
  if (k == 12) throw FormatException('fmt');
}

void main() {
  for (var i = 0; i < 14; i++) {
    try {
      t(i);
      print('none');
    } catch (e) {
      print('caught $e');
      print(e);
      print(e.toString());
    }
  }
}
";

/// A thrown value of any kind shows as its `toString` does.
#[test]
fn thrown_text_run_as_in_dart() {
    assert_flavored_output(
        "dart_thrown_text",
        "dart",
        THROWN_TEXT,
        concat!(
            "caught Instance of 'Refused'\n",
            "Instance of 'Refused'\n",
            "Instance of 'Refused'\n",
            "caught Told: b\n",
            "Told: b\n",
            "Told: b\n",
            "caught Instance of 'Plain'\n",
            "Instance of 'Plain'\n",
            "Instance of 'Plain'\n",
            "caught Said 4\n",
            "Said 4\n",
            "Said 4\n",
            "caught Code.high\n",
            "Code.high\n",
            "Code.high\n",
            "caught 7\n",
            "7\n",
            "7\n",
            "caught [1, 2]\n",
            "[1, 2]\n",
            "[1, 2]\n",
            "caught text\n",
            "text\n",
            "text\n",
            "caught Bad state: bad\n",
            "Bad state: bad\n",
            "Bad state: bad\n",
            "caught 1.0\n",
            "1.0\n",
            "1.0\n",
            "caught Exception: ex\n",
            "Exception: ex\n",
            "Exception: ex\n",
            "caught Invalid argument(s): arg\n",
            "Invalid argument(s): arg\n",
            "Invalid argument(s): arg\n",
            "caught FormatException: fmt\n",
            "FormatException: fmt\n",
            "FormatException: fmt\n",
            "none\n",
        ),
    );
}

const THROWN_OBJECTS: &str = r"
class Mut implements Exception {
  int n = 0;
  Mut(this.n);
  void up() {
    n++;
  }

  String toString() => 'Mut $n';
}

class MutPlain implements Exception {
  int n = 0;
  MutPlain(this.n);
  void up() {
    n++;
  }
}

abstract class Base implements Exception {
  int code();
  String toString() => 'Base ${code()}';
}

class DA extends Base {
  int code() => 1;
}

class DB extends Base {
  int code() => 2;
  String toString() => 'DB';
}

abstract class Bare implements Exception {
  int code();
}

class BA extends Bare {
  int code() => 1;
}

class Gen<T> implements Exception {
  final T v;
  Gen(this.v);
  String toString() => 'Gen $v';
}

class _Hid implements Exception {
  String toString() => 'hid';
}

class Num implements Exception {
  const Num();
}

void t(int k) {
  if (k == 0) {
    final m = Mut(1);
    m.up();
    throw m;
  }
  if (k == 1) throw MutPlain(1);
  if (k == 2) throw DA();
  if (k == 3) throw DB();
  if (k == 4) throw BA();
  if (k == 7) throw Gen(1);
  if (k == 8) throw _Hid();
  if (k == 9) throw const Num();
  if (k == 10) throw Gen<String>('x');
  if (k == 11) throw {'a': 1};
  if (k == 12) throw ['a', 'b'];
  if (k == 13) throw UnimplementedError('u');
  if (k == 14) throw UnsupportedError('u');
  if (k == 15) throw RangeError('r');
  if (k == 16) throw Exception();
  if (k == 17) throw UnimplementedError();
  if (k == 18) throw FormatException();
}

void main() {
  for (var i = 0; i < 20; i++) {
    try {
      t(i);
      print('none');
    } catch (e) {
      print('$i caught $e');
    }
  }
}
";

/// So does an object with state, of a hierarchy, of a generic class or with no
/// field, a collection, and an error built without a message.
#[test]
fn thrown_objects_run_as_in_dart() {
    assert_flavored_output(
        "dart_thrown_objects",
        "dart",
        THROWN_OBJECTS,
        concat!(
            "0 caught Mut 2\n",
            "1 caught Instance of 'MutPlain'\n",
            "2 caught Base 1\n",
            "3 caught DB\n",
            "4 caught Instance of 'BA'\n",
            "none\n",
            "none\n",
            "7 caught Gen 1\n",
            "8 caught hid\n",
            "9 caught Instance of 'Num'\n",
            "10 caught Gen x\n",
            "11 caught {a: 1}\n",
            "12 caught [a, b]\n",
            "13 caught UnimplementedError: u\n",
            "14 caught Unsupported operation: u\n",
            "15 caught RangeError: r\n",
            "16 caught Exception\n",
            "17 caught UnimplementedError\n",
            "18 caught FormatException\n",
            "none\n",
        ),
    );
}

const THROWN_PLACES: &str = r"
import 'dart:async';

class Refused implements Exception {
  final String reason;
  Refused(this.reason);
  @override
  String toString() => 'Refused: $reason';
}

class Bag<T> {
  final T v;
  Bag(this.v);
}

class Odd implements Exception {
  String toString() {
    throw 'inner';
  }
}

abstract class Shape implements Exception {
  String name();
  String toString() => 'shape ${name()}';
}

class Sq extends Shape {
  String name() => 'sq';
}

class Holder {
  Object? last;
  List<Object> seen = [];
  void keep(Object e) {
    last = e;
    seen.add(e);
  }
}

Never fail(String m) => throw UnsupportedError(m);
int pick(int? v) => v ?? (throw ArgumentError('none'));
int cond(bool ok) => ok ? 1 : throw StateError('no');
void show(Object e) => print('shown $e');
void main() {
  try {
    fail('f');
  } catch (e) {
    print('3 $e');
  }
  try {
    pick(null);
  } catch (e) {
    print('5 $e');
  }
  try {
    throw Sq();
  } on Shape catch (e) {
    print('7 $e ${e.name()}');
  }
  try {
    throw Sq();
  } catch (e) {
    print('8 $e');
  }
  try {
    throw Sq();
  } on Exception catch (e) {
    print('9 $e');
  }
  Object? err;
  try {
    throw Refused('kept');
  } catch (e) {
    err = e;
  }
  print('10 ${err != null}');
  try {
    throw 5;
  } on int catch (e) {
    print('11 ${e + 1}');
  }
  try {
    throw true;
  } catch (e) {
    print('12 $e');
  }
  try {
    try {
      throw Refused('deep');
    } finally {
      print('13 finally');
    }
  } catch (e) {
    print('13 $e');
  }
  try {
    try {
      throw Refused('first');
    } finally {
      throw StateError('second');
    }
  } catch (e) {
    print('14 $e');
  }
  try {
    throw Refused('msg');
  } catch (e) {
    print('16 ' + e.toString() + '!');
  }
  for (var i = 0; i < 3; i++) {
    try {
      if (i == 1) throw Refused('i$i');
      print('17 ok $i');
    } catch (e) {
      print('17 $i $e');
      continue;
    }
  }
  final e = StateError('value');
  print('18 $e ${e.message} ${e.toString()}');
  print(e);
  final es = [StateError('x'), StateError('y')];
  print('19 ${es.first}');
  try {
    throw 'a'
        'b';
  } on String catch (e) {
    print('20 ${e.length} $e');
  }
  try {
    throw Refused('typed');
  } on Refused catch (e) {
    print('21 $e ${e.reason.length}');
  } on StateError catch (e) {
    print('no $e');
  }
}
";

/// A `throw` in an expression, under `finally`, in a loop, and an error held in
/// a variable.
#[test]
fn thrown_places_run_as_in_dart() {
    assert_flavored_output(
        "dart_thrown_places",
        "dart",
        THROWN_PLACES,
        concat!(
            "3 Unsupported operation: f\n",
            "5 Invalid argument(s): none\n",
            "7 shape sq sq\n",
            "8 shape sq\n",
            "9 shape sq\n",
            "10 true\n",
            "11 6\n",
            "12 true\n",
            "13 finally\n",
            "13 Refused: deep\n",
            "14 Bad state: second\n",
            "16 Refused: msg!\n",
            "17 ok 0\n",
            "17 1 Refused: i1\n",
            "17 ok 2\n",
            "18 Bad state: value value Bad state: value\n",
            "Bad state: value\n",
            "19 Bad state: x\n",
            "20 2 ab\n",
            "21 Refused: typed 5\n",
        ),
    );
}
