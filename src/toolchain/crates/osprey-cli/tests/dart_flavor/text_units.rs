//! A Dart string's `length` and indexes count UTF-16 code units, where an
//! Osprey string counts bytes ([FLAVOR-DART-STRINGS]).
use super::assert_flavored_output;

const COUNTED: &str = r"
void main() {
  final s = 'héllo wörld 😀!';
  print(s.length);
  print(s.indexOf('w'));
  print(s.indexOf('l', 4));
  print(s.lastIndexOf('l'));
  print(s.substring(1, 4));
  print(s.substring(12));
  print('héé'.split(''));
  print(s.replaceFirst('ö', 'o'));
  for (var i = 0; i < 3; i++) { print(s.substring(i, i + 1)); }
  final List<String> xs = ['é', 'ab'];
  print(xs.map((x) => x.length).toList());
  print(s.isEmpty);
  print('naïve'.compareTo('naz') > 0);
  final names = ['é', 'zz', 'ünï'];
  print(names.map((n) => n.length).toList());
  names.sort((a, b) => a.length.compareTo(b.length));
  print(names);
  print(size('é')); print(names.first.length);
  final m = {'ä': 'öö'};
  print(m['ä']!.length);
  for (final e in m.entries) { print('${e.key.length} ${e.value.length}'); }
  try { print('aé'.substring(3)); } catch (e) { print(e); }
  try { print('aé'.substring(1, 5)); } on RangeError catch (e) { print(e); }
  try { print('aé'.substring(-1)); } catch (e) { print(e); }
}
int size(String s) => s.length;
";

/// Dart would cut the emoji in two here. An Osprey string holds whole
/// characters, so this throws.
const HALVED: &str = r"
void main() {
  try { print('a😀'.substring(2)); } on RangeError catch (e) { print(e); }
  try { print('a😀'.substring(0, 2)); } on RangeError catch (e) { print(e); }
  print('a😀'.substring(1, 3));
}
";

#[test]
fn text_is_counted_as_in_dart() {
    assert_flavored_output(
        "dart_text_counted",
        "dart",
        COUNTED,
        concat!(
            "15\n",
            "6\n",
            "9\n",
            "9\n",
            "éll\n",
            "😀!\n",
            "[h, é, é]\n",
            "héllo world 😀!\n",
            "h\n",
            "é\n",
            "l\n",
            "[1, 2]\n",
            "false\n",
            "true\n",
            "[1, 2, 3]\n",
            "[é, zz, ünï]\n",
            "1\n",
            "1\n",
            "2\n",
            "1 2\n",
            "RangeError (start): Invalid value: Not in inclusive range 0..2: 3\n",
            "RangeError (end): Invalid value: Not in inclusive range 1..2: 5\n",
            "RangeError (start): Invalid value: Not in inclusive range 0..2: -1\n",
        ),
    );
}

#[test]
fn half_a_character_is_never_cut_out() {
    assert_flavored_output(
        "dart_text_halved",
        "dart",
        HALVED,
        concat!(
            "RangeError (start): Cannot cut a character in half: 2\n",
            "RangeError (end): Cannot cut a character in half: 2\n",
            "😀\n",
        ),
    );
}
