use super::effect_execution::assert_flavored_output;

/// [FLAVOR-DART-THROW]: `try`, `catch`, `finally` and `rethrow` over the
/// shared throw effect match stock Dart under GC and ARC: a `catch` replaces
/// the rest of the body, `finally` runs on return, on `break` and
/// `continue`, and while a throw passes through, and locals assigned in the
/// body or a clause reach the code after the `try`. Expected output is
/// `dart run`'s (Dart SDK 3.14.3). A generic class's function field whose parameter is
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

/// #740: with a `throw` in the program, a function-typed field's row carries
/// `Arith` beside `DartThrow`, so a stored closure may call `double.abs()`
/// or `%` and still throw.
#[test]
fn dart_function_field_rows_carry_arith_beside_dart_throw() {
    assert_flavored_output(
        "dart_field_rows_arith",
        "dart",
        r"
class Role {
  final double Function(double) tone;
  final int Function(int) wrap;
  const Role({required this.tone, required this.wrap});
}

double checked(double x) => x > 1000.0 ? throw ArgumentError('big') : x;

class Roles {
  static final Role primary = Role(tone: (s) => checked(s).abs(), wrap: (n) => n % 7);
}

void main() {
  final a = switch (attempt(() => Roles.primary.tone(-4.5))) {
    Success(value: final v) => '$v',
    _ => 'fault',
  };
  final b = switch (attempt(() => Roles.primary.tone(2.25) + Roles.primary.wrap(-3))) {
    Success(value: final v) => '$v',
    _ => 'fault',
  };
  final c = switch (attempt(() => Roles.primary.wrap(23))) {
    Success(value: final v) => '$v',
    _ => 'fault',
  };
  print('$a $b $c');
  try {
    final d = switch (attempt(() => Roles.primary.tone(5000.0))) {
      Success(value: final v) => '$v',
      _ => 'fault',
    };
    print(d);
  } catch (e) {
    print('caught');
  }
}",
        "4.5 6.25 2\ncaught\n",
    );
}

/// [FLAVOR-DART-THROW]: a `try` whose `on` clause names another type lets the
/// exception through whole. The clause names the exception in its own arm, and
/// under ARC the arm that throws it on once freed it on the way out: the
/// handler outside read freed memory or crashed (#894).
#[test]
fn an_exception_no_on_clause_catches_reaches_the_outer_catch() {
    assert_flavored_output(
        "dart_uncaught_on_clauses",
        "dart",
        r"
class Refused implements Exception {
  final String reason;
  Refused(this.reason);
}

void picky(int n) {
  try {
    if (n == 0) {
      print('quiet');
      return;
    }
    throw n == 1 ? 'text $n' : 'late $n';
  } on StateError catch (e) {
    print('state $e');
  }
}

void refuse(int n) {
  try {
    throw Refused('no $n');
  } on StateError catch (e) {
    print('state $e');
  } finally {
    print('tidy $n');
  }
}

void main() {
  for (var n = 0; n < 3; n++) {
    try {
      picky(n);
    } catch (e) {
      final other = 'after ${n + 1}';
      print('outer $e, $other');
    }
    try {
      refuse(n);
    } on Refused catch (e) {
      final other = 'after ${n + 10}';
      print('outer ${e.reason}, $other');
    }
  }
}",
        "quiet\ntidy 0\nouter no 0, after 10\n\
         outer text 1, after 2\ntidy 1\nouter no 1, after 11\n\
         outer late 2, after 3\ntidy 2\nouter no 2, after 12\n",
    );
}

/// [FLAVOR-DART-THROW]: an `on` clause catches by class, never by shape. A
/// clause passes an exception of another class with the same fields on, several
/// clauses may name it alike, and `on Exception` takes what implements it.
#[test]
fn an_on_clause_catches_its_own_class_and_no_other_of_the_same_shape() {
    assert_flavored_output(
        "dart_on_clauses_by_class",
        "dart",
        r"
class Refused implements Exception {
  final String reason;
  Refused(this.reason);
}

class Closed implements Exception {
  final String reason;
  Closed(this.reason);
}

class Panic extends Error {
  final String reason;
  Panic(this.reason);
}

enum Stop { early, late }

void fail(int n) {
  if (n == 0) {
    throw Refused('r$n');
  }
  if (n == 1) {
    throw Closed('c$n');
  }
  if (n == 2) {
    throw Stop.late;
  }
  if (n == 3) {
    throw n;
  }
  if (n == 4) {
    throw 'text $n';
  }
  if (n == 5) {
    throw Panic('p$n');
  }
  print('nothing thrown');
}

String kind(int n) {
  try {
    fail(n);
  } on StateError catch (e) {
    return 'state $e';
  } on Closed catch (e) {
    return 'closed ${e.reason}';
  } on Refused catch (e) {
    return 'refused ${e.reason}';
  } on Stop catch (e) {
    return 'stop $e';
  } on int catch (e) {
    return 'int ${e + 1}';
  } on String catch (e) {
    return 'string ${e.length}';
  } catch (_) {
    return 'other';
  }
  return 'returned';
}

String passedOn(int n) {
  try {
    try {
      fail(n);
    } on Refused catch (e) {
      return 'inner ${e.reason}';
    }
  } on Exception {
    return 'outer exception';
  } catch (_) {
    return 'outer other';
  }
  return 'returned';
}

void main() {
  for (var n = 0; n < 7; n++) {
    print('$n ${kind(n)}, ${passedOn(n)}');
  }
}",
        "0 refused r0, inner r0\n1 closed c1, outer exception\n2 stop Stop.late, outer other\n\
         3 int 4, outer other\n4 string 6, outer other\n5 other, outer other\n\
         nothing thrown\nnothing thrown\n6 returned, returned\n",
    );
}
