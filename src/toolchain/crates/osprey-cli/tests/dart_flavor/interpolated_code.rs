//! Code inside `'${…}'` stands where it is written, in the file and not in the
//! text. Two lists in different texts once shared a place, and with it a type:
//! `print('${[1, 2]}')` before `print('${[p].contains(p)}')` crashed. The
//! expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const PLACES: &str = r"
class P {
  final int n;
  final String s;
  P(this.n, this.s);
  @override
  bool operator ==(Object other) => other is P && other.n == n && other.s == s;
  @override
  int get hashCode => n;
  String label() => '${[n, n + 1].length}:${[s, '$s!'].join('-')}';
}

String names(List<P> all) => '${[for (final p in all) p.s]}';
String sizes(List<P> all) => '${[for (final p in all) p.n]}';

void main() {
  final a = P(4, 'w');
  final b = P(5, 'v');
  print('${[1, 2]}!');
  print('${[a].contains(a)}!');
  print('${['x', 'y']}!');
  print('${[1.5, 2.5]}!');
  print('${[true]}!');
  print('${[a, b].map((p) => p.s).toList()}!');
  print('${[a, b].map((p) => p.n).toList()}!');
  print('${[3, 1].map((n) => n / 2).toList()}!');
  print('${{'k': 1}}');
  print('${{'k': 'v'}}');
  print('${{7, 8}}');
  print('${{'q'}}');
  print(a.label());
  print(names([a, b]));
  print(sizes([a, b]));
  print('${[1, 2]} ${['one', 'two']} ${[a].length}');
  print('${'${[1]}'} ${'${['one']}'}');
  print('''
${[9, 8]}
${['nine', 'eight']}
${[
    a,
    b,
  ].where((p) => p.n > 4).length}
''');
}
";

const PLACES_PRINTS: &str = "\
[1, 2]!
true!
[x, y]!
[1.5, 2.5]!
[true]!
[w, v]!
[4, 5]!
[1.5, 0.5]!
{k: 1}
{k: v}
{7, 8}
{q}
2:w-w!
[w, v]
[4, 5]
[1, 2] [one, two] 1
[1] [one]
[9, 8]
[nine, eight]
1

";

/// Lists, sets, maps and closures of different types at one column of
/// different texts, in functions, in a method, in each other and over lines.
#[test]
fn code_in_a_text_keeps_its_own_types() {
    assert_flavored_output("dart_interpolated_places", "dart", PLACES, PLACES_PRINTS);
}
