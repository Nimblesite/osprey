use super::effect_execution::assert_flavored_output;

/// [FLAVOR-DART-THROW]: `try`, `catch`, `finally` and `rethrow` over the
/// shared throw effect match stock Dart under GC and ARC: a `catch` replaces
/// the rest of the body, `finally` runs on return, on `break` and
/// `continue`, and while a throw passes through, and locals assigned in the
/// body or a clause reach the code after the `try`. Expected output is
/// stock `dart run`'s. A generic class's function field whose parameter is
/// the class's type parameter stores a function that calls that parameter
const EXCEPTIONS_SOURCE: &str = r"
int risky(int n) {
  if (n > 2) {
    throw 'too big: $n';
  }
  return n * 10;
}

int safe(int n) {
  try {
    return risky(n);
  } catch (e) {
    print('caught $e');
    return -1;
  } finally {
    print('finally $n');
  }
}

int tally(int limit) {
  var total = 0;
  var failures = 0;
  for (var i = 0; i < limit; i++) {
    try {
      total += risky(i);
    } catch (e) {
      failures++;
      if (failures == 2) {
        break;
      }
      continue;
    }
    print('ok $i');
  }
  return total * 100 + failures;
}

String layered(int n) {
  var trail = 'start';
  try {
    try {
      risky(n);
      trail = 'clean';
    } finally {
      print('inner finally $n');
    }
  } catch (e) {
    trail = 'outer $e';
  }
  return trail;
}

String again(int n) {
  try {
    try {
      return 'value ${risky(n)}';
    } catch (e) {
      print('first $e');
      rethrow;
    }
  } catch (e) {
    return 'again $e';
  }
}

String direct(int n) {
  var trail = 'start';
  try {
    if (n > 1) {
      throw 'direct $n';
    }
    trail = 'fine $n';
  } catch (e) {
    trail = 'caught $e';
  }
  return trail;
}

int bare(int n) {
  try {
    throw 'bare $n';
  } catch (e) {
    print('caught $e');
    return -n;
  }
}

void quiet() {
  try {
    throw 'quiet';
  } catch (e) {
    print('quiet $e');
  }
}

class Probe<T> {
  final String name;
  final bool Function(T) matches;
  const Probe(this.name, this.matches);
}

Probe<int Function()> throwing() => Probe<int Function()>('throws', (fn) {
  var threw = false;
  try {
    final _ = fn();
  } catch (_) {
    threw = true;
  }
  return threw;
});

void main() {
  final probe = throwing();
  print('${probe.name} ${probe.matches(() => risky(7))} ${probe.matches(() => risky(1))}');
  print(bare(4));
  quiet();
  print(direct(1));
  print(direct(2));
  print(safe(1));
  print(safe(5));
  print(tally(6));
  print(layered(1));
  print(layered(4));
  print(again(2));
  print(again(3));
}
";

/// ([FLAVOR-DART-FIELD-ROWS]), as `flutter_test`'s `throwsA` matchers do.
#[test]
fn dart_try_catch_finally_and_rethrow_match_dart() {
    assert_flavored_output(
        "dart_exceptions",
        "dart",
        EXCEPTIONS_SOURCE,
        "throws true false\ncaught bare 4\n-4\nquiet quiet\nfine 1\ncaught direct 2\nfinally 1\n10\ncaught too big: 5\nfinally 5\n-1\nok 0\nok 1\nok 2\n3002\ninner finally 1\nclean\ninner finally 4\nouter too big: 4\nvalue 20\nfirst too big: 3\nagain too big: 3\n",
    );
}
