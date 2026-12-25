//! Locals of a branch, loop or clause that hide an outer one
//! ([FLAVOR-DART-IMPERATIVE]).
use super::effect_execution::assert_flavored_output;

const SHADOWED_SOURCE: &str = r"
void boom() => throw 'boom';

int pick(int n) {
  var v = n;
  if (n > 0) {
    var v = 9;
    v++;
    print(v);
  } else {
    v += 1;
  }
  return v;
}

int caught(int n) {
  var v = n;
  try {
    var v = 5;
    if (n > 0) boom();
    print(v);
  } catch (_) {
    v += 1;
  }
  return v;
}

int looped(int n) {
  var v = 0;
  var e = 7;
  for (var i = 0; i < n; i++) {
    if (i == 1) {
      var v = 100;
      v += i;
      if (v > 100) continue;
      print(v);
    }
    v += 2;
    if (n > 2) {
      var v = 50;
      v++;
      e += v;
    }
    v += 10;
    switch (i) {
      case 0:
        var v = 3;
        v++;
      case 2:
        v += 1000;
      default:
        v += 1;
    }
  }
  try {
    boom();
  } catch (e) {
    v += 5;
  }
  return v + e;
}

int counted(List<int> xs) {
  var x = 1;
  var i = 40;
  for (final x in xs) {
    for (var i = 0; i < x; i++) {
      if (i > 5) break;
    }
    i += x;
  }
  while (x < 10) {
    var i = x;
    i++;
    x += i;
  }
  return x * 1000 + i;
}

int early(int n) {
  var v = n;
  String? s = 'a';
  if (n > 1) {
    var v = 3;
    String? s = null;
    if (n > 2) {
      v = 8;
      s = 'q';
      return v + s.length;
    }
    v++;
    print('$v $s');
  } else {
    v = 70;
    s = null;
  }
  return v + (s == null ? 0 : s.length);
}

void main() {
  print(pick(0));
  print(pick(1));
  print(caught(1));
  print(caught(0));
  print(looped(4));
  print(counted([1, 2, 9]));
  print('${early(1)} ${early(2)} ${early(3)}');
}";

/// A local that hides an outer one leaves it as it is, and what other code of
/// the same statement writes to the outer one is kept (#897).
#[test]
fn a_local_that_hides_an_outer_one_leaves_its_writes_alone() {
    assert_flavored_output(
        "dart_shadowed_locals",
        "dart",
        SHADOWED_SOURCE,
        "1\n10\n1\n2\n5\n0\n1202\n15052\n4 null\n70 3 9\n",
    );
}
