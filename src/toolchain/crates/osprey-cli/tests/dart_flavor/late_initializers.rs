//! A `late` local with an initializer runs it at its first read, and one read
//! with no value throws ([FLAVOR-DART-LATE-LOCALS], #873, #908). No Dart SDK is
//! at hand: each expected line is worked out by hand from Dart's rules.
use super::{assert_flavored_output, compile, refused_errors};

/// What each program starts with: a call that says when it runs, and which.
const LOAD: &str = r"int calls = 0;
int load(String tag) { calls += 1; print('load $tag'); return calls * 10; }
";

fn assert_late(name: &str, program: &str, expected: &str) {
    assert_flavored_output(name, "dart", &format!("{LOAD}{program}"), expected);
}

const FIRST_READ: &str = r"
int f() { print('f'); return 3; }
String? maybe(bool some) { print('maybe $some'); return some ? 'v' : null; }
int written(bool set) { late int x = load('written'); if (set) { x = 7; } return x; }
int through(bool set) { late int x = load('through'); void put(int v) { x = v; } if (set) { put(7); } return x; }
int stepped() { late int x = load('stepped'); x++; ++x; x -= 5; return x; }
int filled(int? given) { late int? x = given; x ??= load('filled'); return x!; }
int chained() { late final int a = load('a'); late final int b = a + 1; late final int c = a + b; return c; }
void main() {
  late final size = f();
  print('start');
  print(size);
  late final unused = f();
  print('end');
  print(size + size);
  print('${written(true)} ${written(false)}');
  print('${through(true)} ${through(false)}');
  print(stepped());
  print('${filled(4)} ${filled(null)}');
  print(chained());
  late String? none = maybe(false);
  late String? some = maybe(true);
  print('asked');
  print('$none $none $some $some');
  none = 'w';
  print(none);
  late final first = load('first'), second = load('second');
  print(second);
  print(first);
}
";

/// Never read, read twice, written first, written by a closure first, stepped,
/// filled where null, one waiting for another, null as a value, two in one
/// declaration.
#[test]
fn a_late_local_runs_its_initializer_once_at_the_first_read() {
    let expected =
        "start\nf\n3\nend\n6\nload written\n7 10\nload through\n7 20\nload stepped\n27\n\
        load filled\n4 40\nload a\n101\nasked\nmaybe false\nmaybe true\nnull null v v\nw\n\
        load second\n60\nload first\n70\n";
    assert_late("dart_late_first_read", FIRST_READ, expected);
}

const AROUND: &str = r"
class Counter {
  int n = 0;
  int bump(int by) { late final int now = n + by; n = 100; late int spare = load('spare'); n += now; return now; }
}
class Keeper { final int Function() get; Keeper(this.get); }
Keeper keep() { late final int n = load('kept'); return Keeper(() => n); }
int recursive(int k) { late final int rest = recursive(k - 1); if (k == 0) { return 0; } return k + rest; }
int shadow() {
  late final int x = load('outer');
  { late final int x = load('inner'); print(x); }
  int inner() { var x = 3; return x; }
  print(inner());
  return x;
}
int early(int k) {
  late final int v = load('early $k');
  if (k == 0) { return -1; }
  for (var i = 0; i < 5; i++) { if (k > 1) { return v; } k += 1; }
  return -2;
}
int counts() { var n = 0; late final int one = n++; late final int two = n++; final t = two; return t * 100 + one * 10 + n; }
String each(List<int> xs) {
  var out = '';
  for (final x in xs) { late final int sq = x * x + load('sq'); if (x.isEven) { out += '$sq,$sq;'; } }
  return out;
}
String pick(int k) { late final String s = switch (k) { 0 => 'zero', _ => throw 'no $k' }; return s; }
Future<int> later() async { late final int v = load('async'); print('in async'); final r = await Future.value(2); return v + r; }
void main() async {
  var base = 1;
  late final int sum = base + 10;
  base = 5;
  print(sum);
  base = 9;
  print(sum);
  final c = Counter();
  print('${c.bump(1)} ${c.n} ${c.bump(2)} ${c.n}');
  final k = keep();
  print('kept');
  print('${k.get()} ${k.get()}');
  print(recursive(4));
  print(shadow());
  print('${early(0)} ${early(1)} ${early(2)}');
  print(counts());
  print(each([1, 2, 3, 4]));
  var tries = 0;
  int risky() { tries += 1; if (tries < 2) { throw 'risk $tries'; } return tries * 10; }
  late final int hard = risky();
  try { print(hard); } catch (e) { print('caught $e'); }
  print('$hard $hard $tries');
  print(pick(0));
  try { print(pick(5)); } catch (e) { print(e); }
  print(await later());
}
";

/// It sees what the variables around it hold at that read, not where it is
/// written; runs once for each time round a loop; and one that throws runs
/// again at the next read.
#[test]
fn a_late_initializer_sees_the_state_of_its_first_read() {
    let expected = "15\n15\n101 201 102 202\nkept\nload kept\n10 10\n10\nload inner\n20\n3\n\
        load outer\n30\nload early 2\nload early 2\n-1 40 50\n12\nload sq\nload sq\n\
        64,64;86,86;\ncaught risk 1\n20 20 2\nzero\nno 5\nin async\nload async\n82\n";
    assert_late("dart_late_state", AROUND, expected);
}

const KINDS: &str = r"
class Box { final int size; Box(this.size); }
abstract class Shape { int area(); }
class Square extends Shape { final int s; Square(this.s); int area() => s * s; }
void main() {
  late final double half = load('double') / 4;
  late final bool big = half > 1.0;
  late final String text = 'v${load('text')}';
  late final List<int> xs = [load('list'), 2];
  late final Map<String, int> m = {'k': load('map')};
  late final Set<int> s = {load('set'), 1};
  late Box box = Box(load('box'));
  late Shape shape = Square(load('shape'));
  late final untyped = load('untyped') > 2 ? 'a' : 'b';
  late final built = [for (final i in [1, 2]) i * load('built')];
  print('ready');
  print('$big $half $half');
  print('$text $text');
  print('${xs.length} $xs');
  print('${m['k']} $m');
  print(s.length);
  print(box.size + box.size);
  print(shape.area());
  shape = Square(2);
  print(shape.area());
  print(untyped);
  print('${built.length} $built');
}
";

#[test]
fn a_late_initializer_of_every_kind_waits() {
    let expected = "ready\nload double\ntrue 2.5 2.5\nload text\nv20 v20\nload list\n2 [30, 2]\n\
        load map\n40 {k: 40}\nload set\n2\nload box\n120\nload shape\n4900\n4\nload untyped\na\n\
        load built\nload built\n2 [90, 200]\n";
    assert_late("dart_late_kinds", KINDS, expected);
}

const NULLS: &str = r"
dynamic nothing() { print('nothing'); return null; }
Object? object() { print('object'); return null; }
int? number(int k) { print('number $k'); return k > 1 ? k : null; }
void main() {
  late final dynamic a = nothing();
  late final b = nothing();
  late final Object? c = object();
  late final int? d = number(1);
  late final int? e = number(5);
  late dynamic f;
  late Object? g;
  print('ready');
  print('$a $a');
  print('$b $b');
  print('$c $c');
  print('$d ${d ?? -1} ${d == null}');
  print('$e ${e ?? -1} ${e == null}');
  try { print(f); } catch (error) { print(error); }
  try { print(g); } catch (error) { print(error); }
  f = null;
  g = null;
  print('$f $g');
  f = 4;
  g = 'text';
  print('$f $g');
}
";

/// `null` is a value: a local that was given it is not empty, so its
/// initializer does not run again and a read of it does not throw.
#[test]
fn a_late_local_that_holds_null_has_a_value() {
    let expected = "ready\nnothing\nnull null\nnothing\nnull null\nobject\nnull null\n\
        number 1\nnull -1 true\nnumber 5\n5 5 false\n\
        LateInitializationError: Local 'f' has not been initialized.\n\
        LateInitializationError: Local 'g' has not been initialized.\nnull null\n4 text\n";
    assert_late("dart_late_nulls", NULLS, expected);
}

const UNREADY: &str = r"
int i(bool c) { late int n; if (c) { n = 1; } return n; }
double d(bool c) { late double n; if (c) { n = 1.5; } return n; }
num u(bool c) { late num n; if (c) { n = 2.5; } return n; }
bool b(bool c) { late bool n; if (c) { n = false; } return n; }
String s(bool c) { late String text; if (c) { text = ''; } return text; }
int l(bool c) { late List<int> n; if (c) { n = []; } return n.length; }
int m(bool c) { late Map<String, int> n; if (c) { n = {}; } return n.length; }
int e(bool c) { late Set<int> n; if (c) { n = {1}; } return n.length; }
int? o(bool c) { late int? n; if (c) { n = null; } return n; }
int step() { late int n; n += 1; return n; }
int loop(int k) { late int n; for (var i = 0; i < k; i++) { n = i; } return n; }
void tried(Object? Function() run) {
  try { print('${run()}'); } on Error catch (e) { print('$e'); }
}
void main() {
  for (final c in [true, false]) {
    tried(() => i(c)); tried(() => d(c)); tried(() => u(c)); tried(() => b(c)); tried(() => s(c));
    tried(() => l(c)); tried(() => m(c)); tried(() => e(c)); tried(() => o(c));
  }
  tried(() => step()); tried(() => loop(3)); tried(() => loop(0));
}
";

/// #873: each of these answered its type's zero value, which no reader can
/// tell from a value the program gave.
#[test]
fn a_late_local_read_with_no_value_throws_for_every_type() {
    let threw =
        |name: &str| format!("LateInitializationError: Local '{name}' has not been initialized.\n");
    let n = threw("n");
    let given = "1\n1.5\n2.5\nfalse\n\n0\n0\n1\nnull\n";
    let expected = format!(
        "{given}{}{}{}{n}2\n{n}",
        n.repeat(4),
        threw("text"),
        n.repeat(4)
    );
    assert_late("dart_late_unready", UNREADY, &expected);
}

/// `late` costs nothing where it changes nothing: assigned on every path, or
/// given a value nobody can see being made, the program is the one without it.
#[test]
fn a_late_local_that_is_always_ready_adds_no_check() -> std::io::Result<()> {
    let source = r"
int f(bool c) { late int n; if (c) { n = 1; } else { n = 2; } return n; }
int g() { late final int k = 5; late int m = -1; m = m + k; return m; }
int h() { late final List<int> xs = [1, 2]; return xs.length; }
void main() { print(f(true)); print(f(false)); print(g()); print(h()); }
";
    let ir = |name: &str, source: &str| -> std::io::Result<String> {
        let out = compile(name, source, &["--llvm", "--no-warnings"])?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let late = ir("dart_late_ready", source)?;
    assert!(late.contains("define i32 @main"), "{late}");
    assert_eq!(late, ir("dart_late_plain", &source.replace("late ", ""))?);
    Ok(())
}

/// A program that waits is no worse a program: nothing in it is unused.
#[test]
fn a_late_initializer_raises_no_warning_of_its_own() -> std::io::Result<()> {
    let source = r"
int f() => 3;
void main() { var a = 1; late final int b = a + f(); a = 2; print(b); }
";
    let out = compile("dart_late_warn", source, &["--run", "--warnings-as-errors"])?;
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "5\n");
    assert!(out.status.success());
    Ok(())
}

/// One the lowering can't make wait is refused. Running it early would be a
/// wrong answer.
#[test]
fn a_late_local_that_cannot_wait_is_refused() -> std::io::Result<()> {
    let source = r"
int Function() make() { print('make'); return () => 4; }
void main() { late final int Function() f = make(); print(f()); }
";
    let said = refused_errors("dart_late_refused", source)?;
    let why = "a `late` local that holds a function, `f`, with an initializer that runs at its first read, is not supported yet";
    assert!(said.contains(why), "{said}");
    Ok(())
}
