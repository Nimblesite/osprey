use super::effect_execution::assert_flavored_output;

/// Locals and parameters a `try` writes before it throws, at each type a cell
/// holds, in loops, nested `try`s and methods.
const WRITTEN_BEFORE_THROW_SOURCE: &str = r"
int depth(int n) => n > 2 ? throw 'deep $n' : n;

String locals(int n) {
  var step = 'start';
  var count = 0;
  double share = 0.5;
  bool open = false;
  final seen = <int>[];
  try {
    step = 'opened';
    open = true;
    count += 2;
    seen.add(n);
    share = share * 3.0;
    depth(n);
    step = 'done';
    count++;
  } catch (e) {
    step = '$step then $e';
    count += 10;
  } finally {
    open = false;
    seen.add(-n);
  }
  return '$step $count $share $open $seen';
}

String nested(int n) {
  var trail = 'a';
  try {
    trail = '${trail}b';
    try {
      trail = '${trail}c';
      depth(n);
      trail = '${trail}d';
    } on int catch (e) {
      trail = '$trail$e';
    } finally {
      trail = '${trail}e';
    }
    trail = '${trail}f';
  } catch (_) {
    trail = '${trail}g';
    try {
      trail = '${trail}h';
      throw 'again';
    } catch (_) {
      trail = '${trail}i';
    }
  }
  return trail;
}

int loops(int limit) {
  var total = 0;
  for (var i = 0; i < limit; i++) {
    var best = i;
    try {
      best = best * 10;
      if (i == 1) {
        continue;
      }
      if (i == 5) {
        break;
      }
      total += best;
      depth(i);
      best = 1;
    } catch (_) {
      total += best;
    }
    total += best;
  }
  return total;
}

int tries(int n) {
  var count = 0;
  while (count < 50) {
    try {
      count++;
      depth(n - count);
      return count;
    } catch (_) {
      if (count > 3) {
        return -count;
      }
    }
  }
  return 0;
}

int parameter(int n, {int step = 2}) {
  try {
    n = n + 100;
    step++;
    throw 'x';
  } catch (_) {
    return n * 10 + step;
  }
}

int each(List<int> xs) {
  var total = 0;
  for (var x in xs) {
    try {
      x = x * 2;
      if (x > 4) {
        throw 'big';
      }
      x = 1;
    } catch (_) {
      total += 100;
    }
    total += x;
  }
  return total;
}

class Box {
  int held;
  Box(this.held);

  int put(int held) {
    try {
      held = held + 1;
      this.held = held;
      depth(held);
    } catch (_) {
      return held * 100 + this.held;
    }
    return this.held;
  }

  int count(int by) {
    var held = by;
    void add() {
      held = held + 1;
    }

    add();
    return held * 10 + this.held;
  }
}

void main() {
  for (var n = 1; n < 8; n += 3) {
    print('${locals(n)} ${nested(n)} ${loops(n + 4)} ${tries(n)}');
    print('${parameter(n)} ${parameter(n, step: 5)} ${Box(9).put(n)} ${Box(9).count(n)}');
  }
  print(each([1, 2, 3, 4]));
  final twice = (int n) {
    try {
      n = n * 2;
      throw 'x';
    } catch (_) {
      return n;
    }
  };
  print(twice(21));
}";

/// [FLAVOR-DART-THROW]: a `throw` leaves a `try` for its clause with every
/// write made before it, so the clause, the `finally` and the code after read
/// the new value, never the one from before the `try`.
#[test]
fn what_a_try_writes_before_it_throws_is_kept() {
    assert_flavored_output(
        "dart_written_before_throw",
        "dart",
        WRITTEN_BEFORE_THROW_SOURCE,
        "done 3 1.5 false [1, -1] abcdef 232 1\n1013 1016 2 29\n\
         opened then deep 4 12 1.5 false [4, -4] abceghi 232 2\n1043 1046 505 59\n\
         opened then deep 7 12 1.5 false [7, -7] abceghi 232 -4\n1073 1076 808 89\n\
         216\n42\n",
    );
}
