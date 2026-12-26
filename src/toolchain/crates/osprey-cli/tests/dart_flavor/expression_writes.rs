//! Assignments inside expressions, wherever a statement holds one
//! ([FLAVOR-DART-IMPERATIVE]).
use super::{assert_flavored_output, refused_errors};

const INDEX_SOURCE: &str = r"
int branch(bool b) {
  var xs = [1, 2, 3];
  var i = 0;
  if (b) {
    xs[i++] = 9;
  }
  return i * 100 + xs[0];
}

int filled() {
  var xs = [0, 0, 0];
  var i = 0;
  while (i < 3) {
    xs[i++] = 9;
  }
  var s = 0;
  i = 0;
  while (i < 3) {
    s += xs[i++];
  }
  return s * 10 + i;
}

int tried() {
  var i = 0;
  try {
    print(i++);
    print(++i);
    throw 'x';
  } catch (_) {
    i += 10;
  }
  return i;
}

String places() {
  var i = 0;
  final seen = <int>[];
  if (i == 0) {
    final q = i++;
    seen.add(q);
    switch (i++) {
      case 1:
        seen.add(i++);
      default:
        seen.add(-1);
    }
    for (final x in [i++, i++]) {
      seen.add(x);
    }
    seen.add(i = 40);
  }
  return '$seen $i';
}

String own() {
  var i = 0;
  if (i == 0) {
    var i = 7;
    print(i++);
    print(i);
  }
  final up = () => i++;
  up();
  up();
  return '$i';
}

void main() {
  print('${branch(true)} ${branch(false)}');
  print(filled());
  print(tried());
  print(places());
  print(own());
}";

/// A branch, a loop and a `try` carry out what an expression in them assigns,
/// but not a local of their own with that name.
#[test]
fn an_increment_inside_an_expression_outlives_its_block() {
    assert_flavored_output(
        "dart_expression_writes",
        "dart",
        INDEX_SOURCE,
        "109 1\n273\n0\n2\n12\n[0, 2, 3, 4, 40] 40\n7\n8\n2\n",
    );
}

const HEADER_SOURCE: &str = r"
String loops() {
  var i = 0;
  var a = 4;
  while (i++ < 3) {}
  while (a-- > 0) {
    i += a;
  }
  final first = '$i $a';
  do {
    a--;
  } while (i++ < 12);
  final second = '$i $a';
  var s = 0;
  for (var k = 0, j = i++; k++ < 3;) {
    s += k * j;
  }
  while (s > 0 && i++ < 17) {
    s -= 50;
  }
  return '$first | $second | $s $i';
}

String jumps() {
  var i = 0;
  var a = 4;
  do {
    if (i == 2) continue;
    a--;
  } while (i++ < 4 && a > 0);
  while (true) {
    if (i++ > 7) break;
  }
  return '$i $a';
}

String? word(int i) => i < 3 ? 'w$i' : null;

String words() {
  var i = 0;
  String? w;
  var all = '';
  while ((w = word(i)) != null) {
    all += '$w,';
    i++;
  }
  return '$all $w $i';
}

String shortCircuit() {
  var i = 0;
  var a = 4;
  final no = a > 5 && i++ > 0;
  final yes = a > 3 || i++ > 0;
  final before = i;
  final ran = a > 3 && i++ == 0 && i++ == 1;
  final late = (i++ == 9 || i++ == 3) && i++ == 9;
  if (a > 5 && i++ > 0) {
    a = 100;
  }
  return '$no $yes $before $ran $late $i $a';
}

void main() {
  print(loops());
  print(jumps());
  print(words());
  print(shortCircuit());
}";

/// A loop's test and updates assign each turn, and the right side of `&&` or
/// `||` assigns only when it runs.
#[test]
fn a_condition_assigns_only_when_and_as_often_as_it_runs() {
    assert_flavored_output(
        "dart_condition_writes",
        "dart",
        HEADER_SOURCE,
        "10 -1 | 13 -4 | -22 16\n9 0\nw0,w1,w2, null 3\nfalse true 0 true false 5 4\n",
    );
}

const ORDER_SOURCE: &str = r"
int f(int v) {
  print('f$v');
  return v;
}

void main() {
  var i = 0;
  print('$i ${i++} $i');
  var xs = [5, 6, 7];
  xs[i] = i++;
  xs[i++] += i++;
  print('$xs $i');
  i = 0;
  print([i, i++, i, ++i, i]);
  print(i + i++);
  i += i++ + 1;
  print(i);
  print(f(i++) + f(i) + f(i++));
  print(i++ + i++);
  int? n;
  print(n = 3);
  print(n + 1);
  if ((n = 4) > 3) {
    n = 5;
  }
  print(n);
  int? m;
  if ((m = 6) > 3) {
    m = null;
  }
  print(m);
  String? s;
  final t = (s ??= 'x') + 'y';
  print('$s $t');
}";

/// A read sees the assignments before it and none after it, as in Dart.
#[test]
fn an_expression_runs_its_reads_and_assignments_from_left_to_right() {
    assert_flavored_output(
        "dart_expression_order",
        "dart",
        ORDER_SOURCE,
        "0 0 1\n[5, 1, 10] 4\n[0, 0, 1, 2, 2]\n4\n7\nf7\nf8\nf8\n23\n19\n3\n4\n5\nnull\nx xy\n",
    );
}

const CHOICE_SOURCE: &str = r"
String choices(int a) {
  var i = 0;
  var b = 10;
  final picked = a > 3 ? i++ : b++;
  final named = switch (a) {
    4 => 'four${i++}',
    5 => 'five',
    _ => 'other${b++}'
  };
  int? none;
  int? some = 7;
  final filled = none ?? i++;
  final kept = some ?? i++;
  final maybe = a > 4 ? null : b++;
  return '$picked $named $filled $kept $maybe | $i $b';
}

void main() {
  print(choices(4));
  print(choices(5));
  print(choices(1));
}";

/// Only the side that runs assigns.
#[test]
fn a_choice_assigns_on_the_side_it_takes() {
    assert_flavored_output(
        "dart_choice_writes",
        "dart",
        CHOICE_SOURCE,
        "0 four1 2 7 10 | 3 11\n0 five 1 7 null | 2 10\n10 other11 0 7 12 | 1 13\n",
    );
}

const SOMETIMES_SOURCE: &str = r"
void main() {
  for (var i = 0; i < 2; i++) {
    var n = i;
    String? s;
    print('${[if (n > 0) n++]} $n');
    print('${s?.substring(n++)} $n');
    s = n > 0 ? 'text' : null;
    print('${s?.substring(n++)} $n');
    print('${[for (final x in [5, 6]) x + n++]} $n');
    print('${{if (n > 2) 'k': n++ else 'z': n += 10}} $n');
  }
}
";

/// An element under a collection `if` or `for`, and what follows a `?.`,
/// assign each time Dart runs them. These programs were refused.
#[test]
fn an_element_assigns_each_time_it_runs() {
    assert_flavored_output(
        "dart_sometimes_writes",
        "dart",
        SOMETIMES_SOURCE,
        "[] 0\nnull 0\nnull 0\n[5, 7] 2\n{z: 12} 12\n[1] 2\nnull 2\nxt 3\n[8, 10] 5\n{k: 5} 6\n",
    );
}

/// Where an assignment runs only sometimes and cannot be moved ahead of the
/// statement, it is refused rather than always run.
#[test]
fn an_assignment_that_cannot_wait_its_turn_is_refused() -> std::io::Result<()> {
    let said = refused_errors(
        "sometimes_writes",
        r"void main() {
  var i = 0;
  print(switch (i) { 0 when i > 5 => i++, _ => 1 });
}
",
    )?;
    let expected =
        "3:8: Dart flavor: an assignment in a `switch` with a guard is not supported yet";
    assert!(said.contains(expected), "{expected} in {said}");
    Ok(())
}
