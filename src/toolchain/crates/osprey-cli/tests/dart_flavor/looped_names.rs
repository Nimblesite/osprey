//! Lists that change while a loop goes over them, where the loop stands in a
//! literal or the list has another name
//! ([FLAVOR-DART-CHANGED-WHILE-LOOPING]). A `for` in a literal is a loop as one
//! that stands alone, and two names of a list are one list. So Dart throws, or
//! reads the new item.
use super::{assert_flavored_output, refused_errors};

const ITEM: &str = "may get another item while a loop goes over it";
const LENGTH: &str = "Dart throws `Concurrent modification` when the loop goes on";
const GIVEN: &str =
    "changes a collection it is given, and another name it reads would not see that";
const LOST: &str = "changes a collection it is given, and `c` would not see that";

/// Each runs in `main`, after what [`refuses`] puts there.
type Cases<const N: usize> = [(&'static str, &'static str); N];

const LITERALS: Cases<22> = [
    (ITEM, "print([for (final x in c) five(x)]);"),
    (LENGTH, "print([for (final x in c) more(x)]);"),
    (ITEM, "print({for (final x in c) five(x)});"),
    (LENGTH, "print({for (final x in c) more(x)});"),
    (ITEM, "print({for (final x in c) x: five(x)});"),
    (LENGTH, "print({for (final x in c) more(x): x});"),
    (ITEM, "print([for (final x in c) if (x < 3) five(x)]);"),
    (ITEM, "print([for (final x in c) if (five(x) > 0) x]);"),
    (
        LENGTH,
        "print([for (final x in c) if (x < 3) x else more(x)]);",
    ),
    (ITEM, "print([0, for (final x in c) ...[five(x)], 1]);"),
    (LENGTH, "print([for (final x in c) x > 2 ? more(x) : x]);"),
    (LENGTH, "print([for (final x in c) x > 2 && more(x) > 0]);"),
    (LENGTH, "print([for (final x in c) c.remove(x)]);"),
    (
        ITEM,
        "print([for (final x in c) () { c[2] = 5; return x; }()]);",
    ),
    (LENGTH, "print([for (final x in c.reversed) more(x)]);"),
    (
        LENGTH,
        "print([for (final x in c) for (final y in [1]) more(x + y)]);",
    ),
    (
        LENGTH,
        "print([for (final y in [1, 2]) for (final x in c) more(x + y)]);",
    ),
    (
        LENGTH,
        "for (final x in c) { print([for (final y in [x]) more(y)]); }",
    ),
    (
        LENGTH,
        "print([for (final k in m.keys) m.putIfAbsent('${k}b', () => 1)]);",
    ),
    (
        LENGTH,
        "final d = c; print([for (final x in c) d.remove(x)]);",
    ),
    (LENGTH, "print(Own().all());"),
    (LENGTH, "print(all(c));"),
];

const NAMES: Cases<14> = [
    (
        ITEM,
        "final d = c; for (final x in c) { d[2] = 5; print(x); }",
    ),
    (
        ITEM,
        "final d = c; for (final x in d) { c[2] = 5; print(x); }",
    ),
    (
        ITEM,
        "final d = c; for (final x in c) { d.sort(); print(x); }",
    ),
    (
        ITEM,
        "final d = c; for (final x in c) { c[1] = 4; d[2] = 5; print(x); }",
    ),
    (
        ITEM,
        "final d = c; void f() { d[2] = 5; } for (final x in c) { f(); print(x); }",
    ),
    (
        ITEM,
        "final d = c; for (final x in c) { final c = d; c[2] = 5; print(x); }",
    ),
    (
        ITEM,
        "final h = [c]; for (final x in c) { h[0][2] = 5; print(x); }",
    ),
    (
        ITEM,
        "final b = Bag(c); for (final x in c) { b.own[2] = 5; print(x); }",
    ),
    (
        ITEM,
        "final b = Bag(c); for (final x in c) { b.set(); print(x); }",
    ),
    (
        ITEM,
        "final d = c.length > 2 ? c : [0]; for (final x in c) { d[0] = 5; print(x); }",
    ),
    (ITEM, "for (final x in c) { put(c); print(x); }"),
    (
        ITEM,
        "void g(List<int> a) { for (final x in c) { a[2] = 5; print(x); } } g(c);",
    ),
    (LENGTH, "final d = c; for (final x in c) { d.add(x); }"),
    (
        LENGTH,
        "final b = Bag(c); for (final x in c) { b.own.add(x); }",
    ),
];

/// Calls that give a function one list twice.
const TWICE: Cases<16> = [
    (GIVEN, "add(c, c);"),
    (GIVEN, "set(c, c);"),
    (GIVEN, "each(c, c);"),
    (GIVEN, "inner(c, c);"),
    (GIVEN, "via(c, c);"),
    (GIVEN, "any(c, c);"),
    (GIVEN, "named(from: c, to: c);"),
    (GIVEN, "keys(m, m);"),
    (GIVEN, "print(listed(c, c));"),
    (GIVEN, "final b = Bag(c); field(b, b.own);"),
    (GIVEN, "final b = Bag(c); bags(b, b);"),
    (GIVEN, "final b = Bag(c); b.over(b.own);"),
    (GIVEN, "final b = Bag(c); b.from(b.own);"),
    (GIVEN, "shared(top);"),
    (
        GIVEN,
        "void g(List<int> a, List<int> b) { for (final x in a) { b.add(x); } } g(c, c);",
    ),
    (
        GIVEN,
        "final g = (List<int> a, List<int> b) { for (final x in a) { b[2] = 5; print(x); } }; g(c, c);",
    ),
];

/// A closure changes a list that the function around it was given.
const CLOSURES: Cases<6> = [
    (LENGTH, "own(c);"),
    (LENGTH, "ownEach(c);"),
    (LENGTH, "print(ownListed(c));"),
    (LOST, "later(c);"),
    (LOST, "laterNamed(c);"),
    (
        "changing `x` here would not change the other",
        "final h = [c]; for (final x in h) { void f() { x.add(1); } f(); } print(h);",
    ),
];

const FUNCTIONS: [(&str, &str); 20] = [
    ("Bag", "class Bag { List<int> own; Bag(this.own); void set() { own[2] = 5; } void over(List<int> b) { for (final x in own) { b.add(x); } } void from(List<int> b) { for (final x in b) { own.add(x); } } }"),
    ("Own", "class Own { List<int> own = [1, 2]; int more(int x) { own.add(x); return x; } List<int> all() => [for (final x in own) more(x)]; }"),
    ("all", "List<int> all(List<int> c) { int f(int x) { c.add(x); return x; } return [for (final x in c) f(x)]; }"),
    ("put", "void put(List<int> z) { z[2] = 5; }"),
    ("add", "void add(List<int> a, List<int> b) { for (final x in a) { b.add(x); print(x); } }"),
    ("set", "void set(List<int> a, List<int> b) { for (final x in a) { b[2] = 5; print(x); } }"),
    ("each", "void each(List<int> a, List<int> b) { a.forEach((x) { b.add(x); }); }"),
    ("inner", "void inner(List<int> a, List<int> b) { void f(int x) { b.add(x); } for (final x in a) { f(x); } }"),
    ("via", "void via(List<int> a, List<int> b) { over(a, b); } void over(List<int> a, List<int> b) { for (final x in a) { b.add(x); } }"),
    ("any", "bool any(List<int> a, List<int> b) { return a.any((x) { b[2] = 5; return x > 4; }); }"),
    ("named", "void named({required List<int> from, required List<int> to}) { for (final x in from) { to.add(x); } }"),
    ("keys", "void keys(Map<String, int> a, Map<String, int> b) { for (final k in a.keys) { b['${k}x'] = 1; } }"),
    ("listed", "List<bool> listed(List<int> a, List<int> b) => [for (final x in a) b.remove(x)];"),
    ("field", "void field(Bag o, List<int> b) { for (final x in o.own) { b.add(x); } }"),
    ("bags", "void bags(Bag o, Bag p) { for (final x in o.own) { p.own.add(x); } }"),
    ("shared", "final top = [3, 1, 2]; void shared(List<int> a) { for (final x in a) { top.add(x); } }"),
    ("own", "void own(List<int> a) { void f(int x) { a.add(x); } for (final x in a) { f(x); } }"),
    ("ownEach", "void ownEach(List<int> a) { a.forEach((x) { a.add(x); }); }"),
    ("ownListed", "List<int> ownListed(List<int> a) { final f = (int x) { a.add(x); return x; }; return [for (final x in a) f(x)]; }"),
    ("later", "void later(List<int> a) { [1].forEach((x) { a.add(x); }); } void laterNamed(List<int> a) { void f() { a.add(1); } f(); }"),
];

/// The functions that `main` calls, and those that they do. Any other would be
/// refused for what no call here makes it do.
fn called(main: &str) -> String {
    let is_used = |(name, code): &(&str, &str)| {
        let also = code.contains("Bag") && main.contains("Bag(");
        main.contains(&format!("{name}(")) || *name == "later" && main.contains("later") || also
    };
    let used = FUNCTIONS.into_iter().filter(is_used);
    used.map(|(_, code)| code).collect::<Vec<_>>().join("\n")
}

const READS: &str = "print('$c $m');";

/// `last` ends `main`: what reads a list after its change is refused by itself.
fn refuses<const N: usize>(name: &str, cases: Cases<N>, last: &str) -> std::io::Result<()> {
    for (at, (told, main)) in cases.into_iter().enumerate() {
        let made = "final c = [3, 1, 2]; final m = {'a': 1}; \
                    int five(int x) { c[2] = 5; return x; } int more(int x) { c.add(x); return x; }";
        let source = format!("{}\nvoid main() {{ {made} {main} {last} }}\n", called(main));
        let errors = refused_errors(&format!("dart_{name}_{at}"), &source)?;
        assert!(errors.contains(told), "{main}: {errors}");
    }
    Ok(())
}

#[test]
fn a_loop_in_a_literal_follows_the_rule_of_any_loop() -> std::io::Result<()> {
    refuses("looped_literal", LITERALS, READS)
}

#[test]
fn a_list_under_another_name_stays_the_same_until_the_loop_ends() -> std::io::Result<()> {
    refuses("looped_alias", NAMES, READS)
}

#[test]
fn a_function_that_is_given_one_list_twice_is_told() -> std::io::Result<()> {
    refuses("looped_twice", TWICE, "")
}

#[test]
fn a_closure_that_changes_what_the_function_was_given_is_told() -> std::io::Result<()> {
    refuses("looped_closure", CLOSURES, READS)
}

const RUNS: &str = r"
void copy(List<int> a, List<int> b) { for (final x in a) { b.add(x); } }
void first(List<int> a, List<int> b) { for (final x in a) { b.add(x); break; } }
void next(List<int> a, List<int> b) { for (final (i, x) in a.indexed) { b[i] = x + 1; } }
void live(List<int> a) { void f() { a[2] = 5; } for (final x in a) { f(); print(x); } }
int sum(List<int> a) { var n = 0; a.forEach((x) { n += x; }); return n; }
int over(int n) { [1, 2].forEach((x) { n += x; }); return n; }
void main() {
  final c = [3, 1, 2];
  final seen = <int>[];
  int see(int x) { seen.add(x); return x * 2; }
  int more(int x) { c.add(x); return x; }
  print([for (final x in c) see(x)]);
  print({for (final x in c) if (x > 1) x: see(x)});
  print({for (final x in c) for (final y in c) x * y});
  print(seen);
  print([for (final x in c.toList()) more(x)]);
  final List<void Function()> kept = [for (final x in c) () { c.add(x); }];
  kept[0]();
  print('$c ${kept.length}');
  final m = {'a': 1, 'b': 2};
  print([for (final k in m.keys) m[k]! + 1]);
  print([for (final k in m.keys) m.update(k, (v) => v + 1)]);
  for (final x in c) { final own = [for (final y in [x]) y]; own.add(x); seen.addAll(own); }
  print('${seen.length} $m');
  copy([1], [2]);
  first([1], [2]);
  live([3, 1, 2]);
  next([4, 5], [6, 7]);
  final d = [1, 2];
  print('${sum([1, 2])} ${over(3)}');
  next(d, d);
}
";

const RUNS_SAY: &str = "\
[6, 2, 4]
{3: 6, 2: 4}
{9, 3, 6, 1, 2, 4}
[3, 1, 2, 3, 2]
[3, 1, 2]
[3, 1, 2, 3, 1, 2, 3] 6
[2, 3]
[2, 3]
19 {a: 2, b: 3}
3
1
5
3 6
";

#[test]
fn a_loop_whose_list_stays_the_same_runs() {
    assert_flavored_output("dart_looped_names", "dart", RUNS, RUNS_SAY);
}
