//! When a text asks its values for theirs ([FLAVOR-DART-TEXT-ORDER]). Dart's
//! language specification asks each value before the next one is worked out, and
//! the library of Dart's VM asks all of them at the end. A text that would
//! differ is refused. What each running program prints is the same by both.
use super::assert_flavored_output;
use super::lazy_reads::{refuses, Cases};

const LATER: &str = "changes something that a later value of the same text reads";

/// Each `toString` changes something.
const WRITES: &str =
    "int n = 1; List<int> l = [1]; int seen() => n; int get now => n; void bump() { n = 2; } \
    class V { int k = 0; static int s = 0; String toString() { n = 2; k = 5; s = 3; return 'v'; } \
    String own() => '$this $k'; } \
    class W { int k = 0; int get twice => k * 2; } \
    class H { final W w; H(this.w); String toString() { w.k++; return 'h'; } } \
    class C { String toString() { bump(); return 'c'; } } \
    class G { String toString() { l.add(2); return 'g'; } } \
    class R { String toString() { l = [7]; return 'r'; } } \
    class P { final List<int> own; P(this.own); String toString() { own.add(2); return 'p'; } } \
    class D extends V {} enum K { a; String toString() { n = 2; return 'k'; } } \
    String shown<T>(T t) => '$t $n'; final both = [V(), V()]; ";

macro_rules! later {
    ($body:literal) => {
        (LATER, WRITES, concat!($body, " print(c);"))
    };
}

const REFUSED: Cases<26> = [
    later!("final v = V(); print('$v $n');"),
    later!("final v = V(); print('$v and ${n + 1}');"),
    later!("final v = V(); print('$v ${seen()}');"),
    later!("final v = V(); print('$v $now');"),
    later!("final v = V(); print('$v ${v.k}');"),
    later!("final v = V(); print('$v ${V.s}');"),
    later!("final v = V(); print('$n $v x $n');"),
    later!("final v = V(); print('$v ${c.length} $n');"),
    later!("final v = V(); print('$v ${'$n'}');"),
    later!("final v = V(); print('$v ${n > 1 ? 1 : 2}');"),
    later!("final v = V(); print('$v ${[n]}');"),
    later!("final v = V(); print(v.own());"),
    later!("final v = V(); final s = '$v $n'; print(s);"),
    later!("final v = V(); print(c.map((e) => '$v $n').toList());"),
    later!("final v = V(); for (final x in c) { print('$x $v $n'); }"),
    later!("print('${[V()]} $n');"),
    later!("print('${{1: V()}} $n');"),
    later!("print('${D()} $n');"),
    later!("print('${K.a} $n');"),
    later!("print('${C()} $n');"),
    later!("print(shown(V()));"),
    later!("final w = W(); print('${H(w)} ${w.k}');"),
    later!("final w = W(); print('${H(w)} ${w.twice}');"),
    later!("print('${G()} ${l.length}');"),
    later!("print('${G()} ${l[0]}');"),
    later!("print('${R()} $l');"),
];

#[test]
fn a_text_whose_value_changes_what_a_later_one_reads_is_refused() -> std::io::Result<()> {
    refuses("text_order", REFUSED)
}

#[test]
fn a_text_that_changes_a_list_it_was_given_is_refused() -> std::io::Result<()> {
    refuses(
        "text_order_given",
        [
            later!("final a = [1]; print('${P(a)} ${a.length}');"),
            later!("final a = [1]; final p = P(a); print('$p ${p.own.length}');"),
        ],
    )
}

/// The type of what is shown is only known when the text is lowered.
#[test]
fn a_text_of_a_value_whose_type_is_found_late_is_refused() -> std::io::Result<()> {
    refuses(
        "text_order_late",
        [
            later!("for (final x in both) { print('$x $n'); }"),
            later!("for (final x in both) { print('${[x]} $n'); }"),
            later!("print('${both[0]} $n');"),
            later!("try { throw V(); } catch (e) { print('$e $n'); }"),
            later!("dynamic v = V(); print('$v $n');"),
            later!("Object v = V(); print('$v $n');"),
        ],
    )
}

const RUNS: &str = r"
int n = 1;
int other = 7;
List<int> l = [1];
class V {
  int k = 0;
  String toString() { n = n + 1; k++; l.add(n); return 'v'; }
}
class M {
  final int id;
  String? kept;
  M(this.id);
  String toString() { kept = 'm$id'; return 'm$id'; }
}
class T { String toString() { print('text'); return 't'; } }
String both(M a, M b) => '$a $b ${a.id + b.id}';
void main() {
  final v = V();
  final w = V();
  final xs = [3, 1];
  var here = 4;
  print('$n $v');
  print('$n');
  print('$v $l');
  print('$v $w');
  print('$v ${xs.length} $other $here ${xs[0]}');
  print('${n + 1} ${xs.map((e) => e + n).toList()} $v');
  print(both(M(1), M(2)));
  print('${T()} $n ${other + 1}');
  final before = n;
  print('$v $before');
}
";

const RUNS_SAY: &str = "\
1 v
2
v [1, 2, 3]
v v
v 2 7 4 3
7 [9, 7] v
m1 m2 3
text
t 7 8
v 7
";

#[test]
fn a_text_that_every_dart_reads_alike_runs() {
    assert_flavored_output("dart_text_order", "dart", RUNS, RUNS_SAY);
}

/// `V` changes `n`, which every text reads, but no text shows a `V`.
const PLAIN: &str = r"
int n = 1;
class V { String toString() { n = n + 1; return 'v'; } }
enum Side { left, right }
const seeds = [1, 2];
const sides = [Side.left, Side.right];
twice(int x) => x * 2;
List<String> each(List<Side> all, String Function(Side) show) => [for (final x in all) show(x)];
void main() {
  for (final seed in seeds) { print('$seed $n'); }
  for (final side in sides) { print('$side $n'); }
  print('${twice(2)} $n');
  print(each([Side.left, Side.right], (side) => '$side $n'));
  print('${V()}');
  print('$sides $n');
}
";

const PLAIN_SAYS: &str = "\
1 1
2 1
Side.left 1
Side.right 1
4 1
[Side.left 1, Side.right 1]
v
[Side.left, Side.right] 2
";

#[test]
fn a_text_of_numbers_strings_and_enums_runs() {
    assert_flavored_output("dart_text_plain", "dart", PLAIN, PLAIN_SAYS);
}
