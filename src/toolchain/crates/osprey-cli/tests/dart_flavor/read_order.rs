//! When Dart reads what a write or a list reads ([FLAVOR-DART-IMPERATIVE]).
use super::assert_flavored_output;

/// A target of a compound write of type `V`, and how it is written.
const TARGETS: [(&str, &str, &str); 7] = [
    ("field", "class Box { V n = 0; } final box = Box();", "box.n"),
    ("static", "class Box { static V n = 0; }", "Box.n"),
    ("top", "V top = 0;", "top"),
    (
        "property",
        "V kept = 0; class Box { V get n => kept; set n(V v) { kept = v; } } final box = Box();",
        "box.n",
    ),
    (
        "operator",
        "class Box { V n = 0; V operator [](int at) => n; void operator []=(int at, V v) { n = v; } } final box = Box();",
        "box[1]",
    ),
    (
        "element",
        "class Box { List<V> n = [0, 0]; } final box = Box();",
        "box.n[1]",
    ),
    ("captured", "", "own"),
];

/// Each operator with what Dart makes of 20 and 3.
const INTS: [(&str, &str); 9] = [
    ("+=", "23"),
    ("-=", "17"),
    ("*=", "60"),
    ("<<=", "160"),
    (">>=", "2"),
    (">>>=", "2"),
    ("|=", "23"),
    ("&=", "0"),
    ("^=", "23"),
];
const DOUBLES: [(&str, &str); 5] = [
    ("+=", "23.0"),
    ("-=", "17.0"),
    ("*=", "60.0"),
    ("/=", "6.666666666666667"),
    ("%=", "2.0"),
];

/// A program where the right side of each write sets its target to 7.
fn compound(number: &str, target: (&str, &str), operators: &[(&str, &str)]) -> String {
    let (declared, place) = target;
    let up = format!("{number} up() {{ {place} = 7; return 3; }}");
    let (outside, inside) = if declared.is_empty() {
        (String::new(), format!("{number} {place} = 0; {up}"))
    } else {
        (
            format!("{} {up}", declared.replace('V', number)),
            String::new(),
        )
    };
    let writes = operators.iter().map(|(op, _)| {
        format!("  {place} = 20; {place} {op} (i = up()); print('${{{place}}} $i');\n")
    });
    let writes: String = writes.collect();
    format!("{outside}\nvoid main() {{\n  {number} i = 0;\n  {inside}\n{writes}}}\n")
}

/// `x op= y` reads `x` before `y` runs, whatever `x` is, also when `y` assigns
/// a local (#923).
#[test]
fn a_compound_write_reads_its_target_first() {
    for (name, declared, place) in TARGETS {
        for (number, operators, right) in [("int", &INTS[..], "3"), ("double", &DOUBLES[..], "3.0")]
        {
            let lines = operators
                .iter()
                .map(|(_, left)| format!("{left} {right}\n"));
            assert_flavored_output(
                &format!("dart_compound_{name}_{number}"),
                "dart",
                &compound(number, (declared, place), operators),
                &lines.collect::<String>(),
            );
        }
    }
}

const DIVISIONS: &str = r"
class Box { int n = 20; int up() { n = 7; return 3; } }
int divided(Box box) { var i = 0; box.n ~/= (i = box.up()); return box.n * 10 + i; }
int left(Box box) { var i = 0; box.n %= (i = box.up()); return box.n * 10 + i; }
void main() { print(attempt(() => divided(Box()))); print(attempt(() => left(Box()))); }
";

/// The same for the two operators that may fail.
#[test]
fn a_compound_division_reads_its_target_first() {
    assert_flavored_output(
        "dart_compound_division",
        "dart",
        DIVISIONS,
        "Success(63)\nSuccess(23)\n",
    );
}

/// Statements that read and change the same thing, with what Dart prints for
/// each: the values, and then the state [`statement_program`] sets up.
const STATEMENTS: [(&str, &str); 26] = [
    (
        "print([...b.l, b.up(3), b.l.length]);",
        "[1, 2, 3, 4, 5, 3, 6]\n1 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5, 3] 3",
    ),
    (
        "print([...b.l, b.up(2), ...b.l]);",
        "[1, 2, 3, 4, 5, 2, 1, 2, 3, 4, 5, 2]\n1 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5, 2] 2",
    ),
    (
        "print([...b.l, b.l.removeAt(0), ...b.l]);",
        "[1, 2, 3, 4, 5, 1, 2, 3, 4, 5]\n1 3 [4, 5, 6] {x: 1, y: 2} [2, 3, 4, 5] 0",
    ),
    (
        "print([b.l.removeAt(0), a.last, ...a, a.removeAt(1)]);",
        "[1, 6, 4, 5, 6, 5]\n1 3 [4, 6] {x: 1, y: 2} [2, 3, 4, 5] 0",
    ),
    (
        "print([a.length, a.removeAt(0), a.length]);",
        "[3, 4, 2]\n1 3 [5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "print({...m, 'q': b.up(2), 'z': b.n});",
        "{x: 1, y: 2, q: 2, z: 2}\n1 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5, 2] 2",
    ),
    (
        "print({...m, 'q': m.remove('x') ?? 3});",
        "{x: 1, y: 2, q: 1}\n1 3 [4, 5, 6] {y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "print([for (final e in a) e, a.removeAt(0)]);",
        "[4, 5, 6, 4]\n1 3 [5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "print('${[...a]} ${a.removeAt(0)} $a');",
        "[4, 5, 6] 4 [5, 6]\n1 3 [5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "for (final k in [1, 3]) { print([...a, a.removeAt(1)]); a.add(k); }",
        "[4, 5, 6, 5]\n[4, 6, 1, 6]\n1 3 [4, 1, 3] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "a[0] -= (i = a.removeAt(0));",
        "4 3 [0, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "b.l[0] -= b.up(4);",
        "1 3 [4, 5, 6] {x: 1, y: 2} [-3, 2, 3, 4, 5, 4] 4",
    ),
    (
        "b.l[6] = b.up(4) + b.up(3);",
        "1 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5, 4, 11] 7",
    ),
    (
        "b.n = b.n - (i = b.up(2));",
        "2 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5, 2] -2",
    ),
    (
        "i += i++; j += j++ + j;",
        "2 10 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "i -= (i = 5) - i;",
        "1 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "j += (i += (j = a.first));",
        "5 8 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "i += (j = 7) + (i = 2);",
        "10 7 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "print([i, i++, i]);",
        "[1, 1, 2]\n2 3 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "final f = () => j++; j += (i += (j = 4));",
        "5 8 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "final f = () => j++; j -= (i = f());",
        "3 0 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "final f = () => j++; j = j - (i = f());",
        "3 0 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "final f = () => j++; print([j, (j = 4), j]);",
        "[3, 4, 4]\n1 4 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "final f = () => j++; print([j, f(), j]);",
        "[3, 3, 4]\n1 4 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "final f = () => j++; print(j - (i = f()));",
        "0\n3 4 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
    (
        "switch (s(j) < 2 ? m.putIfAbsent('z', () => j++) : 3) { case 1: m['z'] = 2; break; default: j += (i += (j = a.first)); }",
        "s3\n5 8 [4, 5, 6] {x: 1, y: 2} [1, 2, 3, 4, 5] 0",
    ),
];

const STATE: &str = r"
int s(int v) { print('s$v'); return v; }
class Box { List<int> l = [1, 2, 3, 4, 5]; int n = 0; int up(int k) { n += k; l.add(n); return n; } }
";

/// A program that runs each statement on a state of its own, inside `frame`.
fn statement_program(frame: &str) -> String {
    let functions = STATEMENTS.iter().enumerate().map(|(at, (statement, _))| {
        let inside = frame.replace("STATEMENT", statement);
        format!(
            "void run{at}() {{ var i = 1, j = 3; var a = [4, 5, 6]; final m = {{'x': 1, 'y': 2}};
  final b = Box(); {inside}
  print('$i $j $a $m ${{b.l}} ${{b.n}}'); }}\n"
        )
    });
    let calls = (0..STATEMENTS.len()).map(|at| format!("run{at}(); "));
    format!(
        "{STATE}{}void main() {{ {}}}\n",
        functions.collect::<String>(),
        calls.collect::<String>()
    )
}

/// A list, a map or a sum reads each part where Dart does: a spread when it is
/// reached and not after the parts beside it (#924), also inside a `try` and
/// inside a function that writes the variables around it.
#[test]
fn a_statement_reads_what_it_changes_in_turn() {
    let expected = STATEMENTS.iter().map(|(_, lines)| format!("{lines}\n"));
    let expected: String = expected.collect();
    for (name, frame) in [
        ("plain", "STATEMENT"),
        (
            "tried",
            "try { STATEMENT if (i > 90) throw StateError('t'); } on StateError catch (e) { print(e); }",
        ),
        ("kept", "final run = () { STATEMENT }; run();"),
    ] {
        assert_flavored_output(
            &format!("dart_statement_{name}"),
            "dart",
            &statement_program(frame),
            &expected,
        );
    }
}

/// A nullable target of `??=`, declared outside `main` or in it.
const NULLABLE: [(&str, &str, &str, &str); 5] = [
    ("static", "class Box { static int? n; }", "", "Box.n"),
    ("top", "int? top;", "", "top"),
    (
        "field",
        "class Box { int? n; void clear() { n = null; } }",
        "final box = Box();",
        "box.n",
    ),
    ("entry", "", "final m = <String, int>{};", "m['k']"),
    ("local", "", "int? own;", "own"),
];

/// `x ??= v` runs `v` and writes `x` only while `x` is null, and answers what
/// `x` then holds.
#[test]
fn a_null_aware_write_happens_once() {
    for (name, outside, inside, place) in NULLABLE {
        let source = format!(
            "{outside}\nint five() {{ print('five'); return 5; }}\nvoid main() {{\n  {inside}
  for (var i = 0; i < 3; i++) {{ {place} ??= five(); print({place}); }}\n}}\n"
        );
        assert_flavored_output(
            &format!("dart_null_aware_{name}"),
            "dart",
            &source,
            "five\n5\n5\n5\n",
        );
    }
}

const NULL_AWARE_MEMBERS: &str = r"
int? kept;
class Box {
  int? get n { print('get'); return kept; }
  set n(int? v) { print('set $v'); kept = v; }
  int? operator [](int at) { print('get $at'); return kept; }
  void operator []=(int at, int? v) { print('set $at $v'); kept = v; }
}
void main() {
  final box = Box();
  box.n ??= 5; box.n ??= 6; print(kept);
  kept = null;
  box[1] ??= 7; box[2] ??= 8; print(kept);
}
";

/// The setter and `operator []=` are not called for a value that is there.
#[test]
fn a_null_aware_write_calls_no_setter_for_a_value() {
    assert_flavored_output(
        "dart_null_aware_members",
        "dart",
        NULL_AWARE_MEMBERS,
        "get\nset 5\nget\n5\nget 1\nset 1 7\nget 2\n7\n",
    );
}

const WRITTEN_VALUES: &str = r"
int top = 0;
int? empty;
class Box { static int st = 1; static int? none; }
void main() {
  print(top = 7); print(top);
  print(empty = 3); print(empty ??= 4); print(empty);
  print(Box.st = 5); print(Box.none = 6); print(Box.none ??= 8); print(Box.none);
}
";

/// The value of a write to a static or a top-level variable is what was
/// written, not the slot that holds it.
#[test]
fn a_write_answers_the_value_written() {
    assert_flavored_output(
        "dart_written_values",
        "dart",
        WRITTEN_VALUES,
        "7\n7\n3\n3\n3\n5\n6\n6\n6\n",
    );
}

const RUNNING_GETTERS: &str = r"
class C {
  int k = 0;
  int get tick { k = k + 1; return k; }
  int get twice => tick * 2;
  int get called => bump();
  int get plain => k;
  int bump() { k += 10; return k; }
  static int shared = 0;
  static int get next { shared++; return shared; }
  int inside() { var a = 0; return tick + (a = tick * 10) + a; }
}
int top = 0;
int get turn { top = top + 1; return top; }
void main() {
  final c = C(); var a = 5;
  print(c.tick + (a = c.tick * 10) + a);
  print(c.twice + (a = c.tick) + a);
  print(c.called + (a = c.plain) + a);
  print(c.plain + (a = c.tick) + a);
  print(C.next + (a = C.next * 10) + a);
  print(turn + (a = turn * 10) + a);
  print(C().inside());
  print([c.plain, a = c.tick, c.plain, a]);
  print('${c.tick} ${a = c.tick} ${c.plain}');
  final list = [1, 2]; list.add(list.length + (a = list.length) + a);
  print(list);
}
";

/// A getter that runs code runs in its turn beside an assignment (#969): each
/// answer is worked out from left to right, as Dart does.
#[test]
fn a_getter_that_runs_code_runs_in_turn() {
    assert_flavored_output(
        "dart_running_getters",
        "dart",
        RUNNING_GETTERS,
        // 1+20+20, 6+4+4, 14+14+14, 14+15+15, 1+20+20, 1+20+20, 1+20+20
        "41\n14\n42\n44\n41\n41\n41\n[15, 16, 16, 16]\n17 18 18\n[1, 2, 6]\n",
    );
}
