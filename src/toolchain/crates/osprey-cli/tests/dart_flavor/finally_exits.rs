//! A `finally` that returns, breaks or continues ([FLAVOR-DART-THROW]).
use super::effect_execution::assert_flavored_output;

const EXIT_SOURCE: &str = r"
int plain() {
  try {
    return 1;
  } finally {
    return 2;
  }
}

int caught(bool t) {
  try {
    if (t) throw 'x';
    return 1;
  } catch (_) {
    return 2;
  } finally {
    return 3;
  }
}

int swallowed() {
  try {
    throw 'x';
  } finally {
    return 4;
  }
}

int sometimes(int k) {
  var log = 0;
  try {
    log += 1;
    if (k > 5) throw 'big';
    if (k > 2) return log;
  } finally {
    log += 10;
    if (k == 4 || k == 7) return log * 100;
  }
  return log;
}

int broken() {
  var n = 0;
  for (var i = 0; i < 10; i++) {
    try {
      if (i == 2) throw 'x';
      n += i;
    } finally {
      if (i == 2) break;
      n += 100;
    }
  }
  return n;
}

int continued() {
  var n = 0;
  for (var i = 0; i < 5; i++) {
    try {
      if (i.isEven) throw 'x';
      if (i == 3) return -1;
      n += i;
    } catch (e) {
      n += 10;
      if (i == 4) throw 'again';
    } finally {
      n += 100;
      if (i > 1) continue;
    }
    n += 1000;
  }
  return n;
}

String nested() {
  final log = <String>[];
  String run() {
    try {
      try {
        throw 'a';
      } finally {
        log.add('in');
        return 'inner';
      }
    } finally {
      log.add('out');
    }
  }

  final got = run();
  return '$got $log';
}

void main() {
  print(plain());
  print('${caught(true)} ${caught(false)}');
  print(swallowed());
  for (final k in [1, 3, 4, 6, 7]) {
    try {
      print('$k ${sometimes(k)}');
    } catch (e) {
      print('$k threw $e');
    }
  }
  print(broken());
  print(continued());
  print(nested());
}";

/// How the `finally` leaves wins over how the `try` was left, a thrown value
/// included, and what both wrote is kept.
#[test]
fn a_finally_that_exits_decides_how_the_try_is_left() {
    assert_flavored_output(
        "dart_finally_exits",
        "dart",
        EXIT_SOURCE,
        "2\n3 3\n4\n1 11\n3 1\n4 1100\n6 threw big\n7 1100\n201\n2531\ninner [in, out]\n",
    );
}
