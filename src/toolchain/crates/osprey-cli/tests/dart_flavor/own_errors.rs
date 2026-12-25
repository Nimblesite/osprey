//! The errors Dart raises itself, caught by their class
//! ([FLAVOR-DART-THROW], #890).
use super::assert_flavored_output;

const OWN_ERRORS: &str = r"
class Named {
  final String text;
  Named(this.text);
  @override
  String toString() => 'Named $text';
}

String kind(void Function() run) {
  try {
    run();
  } on RangeError catch (e) {
    return 'range';
  } on ArgumentError catch (e) {
    return 'argument ${e.message}';
  } on StateError catch (e) {
    return 'state ${e.message}';
  } on TypeError {
    return 'type';
  } on UnsupportedError catch (e) {
    return 'unsupported ${e.message}';
  } on AssertionError {
    return 'assertion';
  } on FormatException catch (e) {
    return 'format';
  } on Exception catch (e) {
    return 'exception $e';
  } on Error {
    return 'error';
  } on String catch (text) {
    return 'text $text';
  } catch (e) {
    return 'other $e';
  }
  return 'none';
}

void need(int? value) {
  print(value!);
}

void main() {
  final xs = [1, 2];
  final empty = <int>[];
  Object word = 'a';
  var less = -1;
  print(kind(() => print(xs[7])));
  print(kind(() => print(xs[less])));
  print(kind(() => print(empty.first)));
  print(kind(() => print(empty.last)));
  print(kind(() => print(xs.single)));
  print(kind(() => print(xs.firstWhere((x) => x > 5))));
  print(kind(() => print(int.parse('five'))));
  print(kind(() => need(null)));
  print(kind(() => print((word as int) + 1)));
  print(kind(() => print('abc'.substring(5))));
  print(kind(() => print((1 / 0).toInt())));
  print(kind(() => throw 'Bad state: No element'));
  print(kind(() => throw 'List index out of range'));
  print(kind(() => throw 'plain'));
  print(kind(() => throw 12));
  print(kind(() => throw Named('one')));
  print(kind(() => throw StateError('mine')));
  print(kind(() => throw Exception('mine')));
  print(kind(() => print('fine')));
  try {
    print(empty.first);
  } catch (e) {
    print('$e ${e is StateError} ${e is Error} ${e is Exception} ${e is String}');
  }
  try {
    throw 'Bad state: No element';
  } catch (e) {
    print('$e ${e is StateError} ${e is Error} ${e is Exception} ${e is String}');
  }
  try {
    try {
      print(empty.first);
    } on FormatException {
      print('not here');
    }
  } on StateError catch (e) {
    print('outer ${e.message}');
  }
  try {
    try {
      print(empty.first);
    } catch (e) {
      print('again');
      rethrow;
    }
  } on StateError catch (e) {
    print(e);
  }
}
";

/// An `on` clause finds what `xs[9]`, `n!` or `int.parse` throws, and never a
/// text the program throws that only reads like one.
#[test]
fn own_errors_run_as_in_dart() {
    assert_flavored_output(
        "dart_own_errors",
        "dart",
        OWN_ERRORS,
        concat!(
            "range\n",
            "range\n",
            "state No element\n",
            "state No element\n",
            "state Too many elements\n",
            "state No element\n",
            "format\n",
            "type\n",
            "type\n",
            "range\n",
            "unsupported Infinity or NaN toInt\n",
            "text Bad state: No element\n",
            "text List index out of range\n",
            "text plain\n",
            "other 12\n",
            "other Named one\n",
            "state mine\n",
            "exception Exception: mine\n",
            "fine\n",
            "none\n",
            "Bad state: No element true true false false\n",
            "Bad state: No element false false false true\n",
            "outer No element\n",
            "again\n",
            "Bad state: No element\n",
        ),
    );
}
