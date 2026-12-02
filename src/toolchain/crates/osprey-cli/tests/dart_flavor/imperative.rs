use super::effect_execution::assert_flavored_output;

/// [FLAVOR-DART-IMPERATIVE]: assignments inside `if` branches reach the code
/// after the `if`, and `while` and C-style `for` loops run with `break`,
/// `continue` and `return`, as stock Dart does, under GC and ARC.
#[test]
fn dart_branch_assignments_and_loops_match_dart() {
    let source = r"
int sumTo(int n) {
  int total = 0;
  int i = 0;
  while (i < n) {
    i++;
    if (i == 3) continue;
    if (i > 7) break;
    total += i;
  }
  return total;
}

int firstSquareOver(int limit) {
  for (int i = 0; i < 100; i++) {
    if (i * i > limit) return i;
  }
  return -1;
}

String classify(int x) {
  String label = 'small';
  if (x > 10) {
    label = 'big';
  } else if (x > 5) {
    label = 'medium';
  }
  return label;
}

int nested(int n) {
  int count = 0;
  for (int i = 0; i < n; i++) {
    int j = 0;
    while (j < i) {
      count += j;
      j++;
    }
  }
  return count;
}

int sumLarge() {
  int big = 0;
  for (int k = 0; k < 1000000; k++) {
    big += k;
  }
  return big;
}

void main() {
  int x = 0;
  final bool c = 1 < 2;
  if (c) {
    x = 1;
  }
  int y = 5;
  if (!c) {
    y = 6;
  } else {
    y = y * 2;
  }
  print('$x $y ${sumTo(10)} ${firstSquareOver(50)} ${firstSquareOver(100000)} ${classify(3)} ${classify(7)} ${classify(20)} ${nested(5)} ${sumLarge()}');
}
";
    assert_flavored_output(
        "dart_imperative",
        "dart",
        source,
        "1 10 25 8 -1 small medium big 10 499999500000\n",
    );
}
