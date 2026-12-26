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

/// One local of each kind of initializer whose type Dart infers, each written
/// by a `try` that throws in the second call.
const INFERRED_SOURCE: &str = r"
void boom(int n) {
  if (n > 1) {
    throw 'boom';
  }
}

String go(int n, List<int> xs, String s, Map<String, int> m) {
  var a = xs.length;
  var b = s.length - xs.length;
  var c = m.length;
  var d = xs.isEmpty;
  var e = s.indexOf('b');
  var f = xs.contains(2);
  var g = s.trim();
  var h = xs.sublist(1);
  var i = m.containsKey('k');
  var j = s.toUpperCase();
  var k = xs.map((x) => x + 1).toList();
  var l = n.toDouble();
  var o = xs.first;
  var p = s.split('b');
  var q = xs.length > 2 ? xs[0] : n;
  var r = m['k'] ?? 9;
  var t = p.join('-');
  var u = !d;
  Object z = n;
  var v = z is int;
  var w = switch (n) { 1 => 'one', _ => 'more' };
  try {
    v = !v;
    w = '$w.';
    a++;
    b++;
    c++;
    d = !d;
    e += 10;
    f = !f;
    g = '$g!';
    h.add(9);
    i = !i;
    j = '$j?';
    k.add(7);
    l = l + 0.5;
    o--;
    p.add('z');
    q *= 3;
    r *= 2;
    t = '$t;';
    u = !u;
    boom(n);
  } catch (_) {
    a = -a;
  }
  return '$a $b $c $d $e $f $g $h $i $j $k $l $o $p $q $r $t $u $v $w';
}

void main() {
  print(go(1, [1, 2, 3], 'abc', {'k': 4}));
  print(go(2, [4, 5], 'xyzb', {}));
}";

/// [FLAVOR-DART-THROW]: an inferred type makes a cell as a written one does.
#[test]
fn a_try_keeps_its_writes_to_locals_of_every_inferred_type() {
    assert_flavored_output(
        "dart_inferred_before_throw",
        "dart",
        INFERRED_SOURCE,
        "4 1 2 true 11 false abc! [2, 3, 9] false ABC? [2, 3, 4, 7] 1.5 0 [a, c, z] 3 8 a-c; false \
         false one.\n\
         -3 3 1 true 13 true xyzb! [5, 9] true XYZB? [5, 6, 7] 2.5 3 [xyz, , z] 6 18 xyz-; false \
         false more.\n",
    );
}

/// Loops, branches and switches around a `try`, and a loop's own counter.
const REGIONS_SOURCE: &str = r"
void boom() => throw 'boom';

class Row {
  final int count;
  Row(this.count);
}

int counters() {
  var out = 0;
  for (var j = 0; j < 4;) {
    try {
      j++;
      boom();
    } catch (_) {
      print(j);
      out += j;
    }
  }
  for (var j = 10, k = 0; j > 0; j--) {
    try {
      j -= 2;
      k++;
      if (j == 1) {
        boom();
      }
    } catch (_) {
      out += 100 * k;
    }
    out += j;
  }
  final fns = <int Function()>[];
  for (var j = 0; j < 3; j++) {
    fns.add(() => j);
  }
  for (final f in fns) {
    out = out * 10 + f();
  }
  return out;
}

int parsed(String text) {
  var x = int.parse(text);
  try {
    x = x * 2;
    boom();
  } catch (_) {
    return x;
  }
  return 0;
}

int switched(int n) {
  var x = 0;
  try {
    x = 1;
    switch (n) {
      case 1:
        x = 10;
        throw 'one';
      case 2:
        x = 20;
        break;
      default:
        x = 30;
    }
  } catch (_) {
    x++;
  }
  return x;
}

int looped(List<int> xs, Map<String, int> m, int k) {
  var out = 0;
  for (final v in xs) {
    var x = v;
    var y = v + 1;
    var z = xs[0];
    var w = m['a'] ?? 0;
    var u = -k;
    var t = xs.fold(0, (int a, int b) => a + b);
    try {
      x = x * 2;
      y = y * 2;
      z = z * 2;
      w = w * 2;
      u = u * 2;
      t = t * 2;
      if (v == 2) {
        throw 'x';
      }
    } catch (e) {
      out += 1000;
    }
    out += x + y + z + w + u + t;
  }
  if (out > 0) {
    var x = xs[1];
    try {
      x = x + 1;
      throw 'y';
    } catch (e) {
      out += x;
    }
  }
  return out;
}

int fields(Row row, List<Row> rows) {
  var total = 0;
  for (final r in rows) {
    var a = r.count;
    var b = row.count;
    if (a > 1) {
      var c = rows.length;
      try {
        a = 50;
        b++;
        c++;
        throw 'x';
      } catch (_) {
        total += c;
      }
    }
    total += a + b;
  }
  return total;
}

void main() {
  print(counters());
  print(parsed('4'));
  print('${switched(1)} ${switched(2)} ${switched(3)}');
  print(looped([1, 2], {'a': 3}, 4));
  print(fields(Row(7), [Row(1), Row(2)]));
}";

/// [FLAVOR-DART-THROW]: the same inside a loop or a branch, for the counter of
/// a C-style `for`, and where the branch that throws changes nothing else.
#[test]
fn a_try_inside_a_loop_or_branch_keeps_its_writes() {
    assert_flavored_output(
        "dart_regions_before_throw",
        "dart",
        REGIONS_SOURCE,
        "1\n2\n3\n4\n24012\n8\n11 20 30\n1031\n69\n",
    );
}

/// Locals typed by what a generic function answers, and one of a type
/// parameter's own type.
const GENERIC_SOURCE: &str = r"
void boom() => throw 'boom';

class Row {
  final int count;
  Row(this.count);
}

T same<T>(T x) => x;

List<T> twice<T>(List<T> xs) => [...xs, ...xs];

int generic(Row row, List<Row> rows) {
  var total = 0;
  for (final r in rows) {
    var a = same(r.count);
    var b = row.count;
    var c = rows.length;
    var d = r.count > 1 ? 1 : 2;
    var e = 1.5;
    var f = 'x$a';
    var g = [a, b];
    var h = {'k': a};
    try {
      a++;
      b++;
      c++;
      d++;
      e = e * 2;
      f = '$f!';
      g.add(c);
      h['z'] = d;
      if (r.count > 1) {
        a = 50;
        boom();
      }
    } catch (_) {
      total += 1000;
    }
    print('$a $b $c $d $e $f $g ${h.length}');
    total += a + b + c + d;
  }
  return total;
}

int kept<T>(List<T> xs) {
  var all = 0;
  for (final x in xs) {
    var out = <T>[];
    try {
      out.add(x);
    } finally {
      all += out.length;
    }
  }
  return all;
}

void main() {
  print(generic(Row(7), [Row(1), Row(2)]));
  final names = ['a', 'b'];
  final count = kept(names);
  var more = twice(names);
  try {
    more.add('c');
    throw 'x';
  } catch (_) {
    print('$more $count');
  }
}";

/// [FLAVOR-DART-THROW]: a generic call's result has the type its arguments
/// give it, so a local that holds one keeps its writes too.
#[test]
fn a_try_keeps_its_writes_to_the_results_of_generic_calls() {
    assert_flavored_output(
        "dart_generic_before_throw",
        "dart",
        GENERIC_SOURCE,
        "2 8 3 3 3.0 x1! [1, 7, 3] 2\n50 8 3 2 3.0 x2! [2, 7, 3] 2\n1079\n[a, b, a, b, c] 2\n",
    );
}
