//! `on` clauses over `dart:core` errors and classes of the program
//! ([FLAVOR-DART-THROW], #890).
use super::assert_flavored_output;

const CAUGHT_BY_CLASS: &str = r"
class Refused implements Exception {
  final String reason;
  Refused(this.reason);
  @override
  String toString() => 'Refused: $reason';
}

class Stop implements Exception {}

class Halt extends Error {
  final int code;
  Halt(this.code);
}

void raise(int k) {
  switch (k) {
    case 0:
      throw StateError('s');
    case 1:
      throw ArgumentError('a');
    case 2:
      throw RangeError('r');
    case 3:
      throw UnimplementedError('ui');
    case 4:
      throw UnsupportedError('us');
    case 5:
      throw FormatException('f');
    case 6:
      throw Exception('e');
    case 7:
      throw Refused('no');
    case 8:
      throw Stop();
    case 9:
      throw Halt(4);
    case 10:
      throw 'text';
    case 11:
      throw const FormatException('cf');
    case 12:
      throw AssertionError('said');
    default:
      throw AssertionError();
  }
}

String kind(int k) {
  try {
    raise(k);
  } on StateError catch (e) {
    return 'state ${e.message} $e';
  } on RangeError catch (e) {
    return 'range ${e.message} $e';
  } on ArgumentError catch (e) {
    return 'arg ${e.message} $e';
  } on UnimplementedError catch (e) {
    return 'unimpl ${e.message} ${e.toString()}';
  } on UnsupportedError catch (e) {
    return 'unsup ${e.message} $e';
  } on FormatException catch (e) {
    return 'format ${e.message} $e';
  } on Refused catch (e) {
    return 'refused ${e.reason} $e';
  } on Halt catch (e) {
    return 'halt ${e.code} $e';
  } on Exception catch (e) {
    return 'exception $e ${e.toString()}';
  } on Error catch (e) {
    return 'error $e';
  } catch (e) {
    return 'other $e';
  }
  return 'none';
}

String wide(int k) {
  try {
    raise(k);
  } on ArgumentError catch (e) {
    return 'arg ${e.message} $e';
  } on UnsupportedError catch (e) {
    return 'unsup ${e.message} $e';
  } on Error {
    return 'an error';
  } on Exception {
    return 'an exception';
  } catch (_) {
    return 'neither';
  }
  return 'none';
}

void through(int k) {
  try {
    raise(k);
  } catch (e) {
    print('  saw $e');
    rethrow;
  } finally {
    print('  after');
  }
}

void again(int k) {
  try {
    raise(k);
  } catch (e) {
    throw e;
  }
}

void narrowed(int k) {
  try {
    raise(k);
  } on StateError catch (e) {
    rethrow;
  } on Refused catch (e) {
    throw e;
  }
}

void main() {
  for (var i = 0; i < 14; i++) {
    print('$i ${kind(i)} / ${wide(i)}');
  }
  for (final i in [0, 7, 8, 9, 10, 13]) {
    try {
      through(i);
    } catch (e) {
      print('out $e');
    }
    try {
      again(i);
    } catch (e) {
      print('again $e');
    }
    try {
      narrowed(i);
    } catch (e) {
      print('narrowed $e');
    }
  }
  try {
    raise(7);
  } catch (e) {
    final text = () => 'in closure $e';
    print(text());
    [1, 2].forEach((e) {
      print('loop $e');
    });
    if (e is Refused) {
      print('is refused ${e.reason} $e');
    }
    if (e is! Stop) print('not stop');
    print(e is Exception);
    print(e is Error);
    try {
      raise(8);
    } catch (f) {
      print('$e then $f');
    }
    try {
      raise(8);
    } catch (e) {
      print('inner $e');
    }
    print('still $e');
    final shown = e.toString();
    print(shown.length);
    {
      final e = 5;
      print('hides $e');
    }
    void show(Object e) => print('param $e');
    show(3);
  }
  try {
    raise(0);
  } catch (e, s) {
    print('with stack $e');
  }
  try {
    raise(0);
  } catch (e) {
    print(e is StateError);
    print(e is ArgumentError);
    print(e is Error);
    if (e is StateError) print('msg ${e.message}');
  }
}
";

/// `on` picks an error, one above it and a class of the program, and `rethrow`,
/// `throw e` and a nested `catch` keep what was thrown.
#[test]
fn caught_by_class_run_as_in_dart() {
    assert_flavored_output(
        "dart_caught_by_class",
        "dart",
        CAUGHT_BY_CLASS,
        concat!(
            "0 state s Bad state: s / an error\n",
            "1 arg a Invalid argument(s): a / arg a Invalid argument(s): a\n",
            "2 range r RangeError: r / arg r RangeError: r\n",
            "3 unimpl ui UnimplementedError: ui / unsup ui UnimplementedError: ui\n",
            "4 unsup us Unsupported operation: us / unsup us Unsupported operation: us\n",
            "5 format f FormatException: f / an exception\n",
            "6 exception Exception: e Exception: e / an exception\n",
            "7 refused no Refused: no / an exception\n",
            "8 exception Instance of 'Stop' Instance of 'Stop' / an exception\n",
            "9 halt 4 Instance of 'Halt' / an error\n",
            "10 other text / neither\n",
            "11 format cf FormatException: cf / an exception\n",
            "12 error Assertion failed: \"said\" / an error\n",
            "13 error Assertion failed / an error\n",
            "  saw Bad state: s\n",
            "  after\n",
            "out Bad state: s\n",
            "again Bad state: s\n",
            "narrowed Bad state: s\n",
            "  saw Refused: no\n",
            "  after\n",
            "out Refused: no\n",
            "again Refused: no\n",
            "narrowed Refused: no\n",
            "  saw Instance of 'Stop'\n",
            "  after\n",
            "out Instance of 'Stop'\n",
            "again Instance of 'Stop'\n",
            "narrowed Instance of 'Stop'\n",
            "  saw Instance of 'Halt'\n",
            "  after\n",
            "out Instance of 'Halt'\n",
            "again Instance of 'Halt'\n",
            "narrowed Instance of 'Halt'\n",
            "  saw text\n",
            "  after\n",
            "out text\n",
            "again text\n",
            "narrowed text\n",
            "  saw Assertion failed\n",
            "  after\n",
            "out Assertion failed\n",
            "again Assertion failed\n",
            "narrowed Assertion failed\n",
            "in closure Refused: no\n",
            "loop 1\n",
            "loop 2\n",
            "is refused no Refused: no\n",
            "not stop\n",
            "true\n",
            "false\n",
            "Refused: no then Instance of 'Stop'\n",
            "inner Instance of 'Stop'\n",
            "still Refused: no\n",
            "11\n",
            "hides 5\n",
            "param 3\n",
            "with stack Bad state: s\n",
            "true\n",
            "false\n",
            "true\n",
            "msg s\n",
        ),
    );
}
