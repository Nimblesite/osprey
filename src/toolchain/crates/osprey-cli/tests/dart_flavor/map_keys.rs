//! Maps keyed by values that are not strings ([FLAVOR-DART-MAP-KEYS], #901).
use super::{assert_flavored_output, refused_errors};

const MAP_KEYS: &str = r"
enum Suit { clubs, hearts, spades }

void main() {
  final by = <Suit, int>{Suit.clubs: 1, Suit.hearts: 2};
  by[Suit.spades] = 3;
  print('${by.length} ${by[Suit.clubs]} ${by[Suit.hearts]} ${by[Suit.spades]}');
  print('${by.containsKey(Suit.hearts)} ${by.remove(Suit.hearts)} ${by[Suit.hearts]}');
  var seen = 0;
  for (final suit in by.keys) {
    seen += suit == Suit.spades ? 10 : 1;
  }
  for (final entry in by.entries) {
    if (entry.key == Suit.clubs) seen += 100 * entry.value;
  }
  by.forEach((suit, n) {
    if (suit == Suit.spades) seen += 1000 * n;
  });
  print(seen);
  final groups = <Suit, List<int>>{};
  groups.putIfAbsent(Suit.clubs, () => []).add(4);
  (groups[Suit.hearts] ??= []).add(5);
  groups[Suit.clubs]!.add(6);
  print('${groups[Suit.clubs]} ${groups[Suit.hearts]} ${groups[Suit.spades]}');
  final flags = <bool, String>{true: 'yes', false: 'no'};
  print('${flags[true]} ${flags[1 > 2]} ${flags.length}');
  final names = by.map((suit, n) => MapEntry(n, suit == Suit.clubs ? 'c' : 's'));
  print('${names[1]} ${names[3]}');
}
";

/// Enum and `bool` keys stay apart and read back as what they were.
#[test]
fn map_keys_run_as_in_dart() {
    assert_flavored_output(
        "dart_map_keys",
        "dart",
        MAP_KEYS,
        concat!(
            "3 1 2 3\n",
            "true 2 null\n",
            "3111\n",
            "[4, 6] [5] null\n",
            "yes no 2\n",
            "c s\n",
        ),
    );
}

/// Two keys with no text to tell them apart by would share an entry.
#[test]
fn a_key_without_a_text_of_its_own_is_refused() -> std::io::Result<()> {
    let source = r"
class Cell {
  final int row;
  const Cell(this.row);
  @override
  bool operator ==(Object other) => other is Cell && other.row == row;
  @override
  int get hashCode => row;
}
void main() {
  final cells = <Cell, String>{Cell(1): 'a', Cell(2): 'b'};
  print(cells.length);
}";
    let said = refused_errors("dart_cell_keys", source)?;
    assert!(said.contains("`Map` key of type `Cell`"), "{said}");
    assert!(said.contains(":11:"), "{said}");
    Ok(())
}

const NUMBERS: &str = r"
void main() {
  final zero = 0.0;
  final under = -zero;
  final m = <double, String>{};
  m[1] = 'one';
  m[0.5] = 'half';
  m[zero] = 'zero';
  m[under] = 'under';
  print('${m[1.0]} ${m[0.0]} ${m[under]} ${m.length}');
  print('${m.containsKey(under)} ${m.containsKey(1)} ${m.remove(1)}');
  print('${m.keys.toList()} $m');
  final far = {1 / 0.0: 'inf', -1 / 0.0: 'under', 1e21: 'big', 1e-7: 'small', 100.0: 'round', 123456789.0: 'long'};
  print('$far ${far[1 / 0.0]} ${far[-1 / 0.0]} ${far[1e21]} ${far[1e-7]} ${far[100]}');
  for (final key in far.keys) {
    print(key * 2);
  }
  final any = <num, String>{};
  any[1] = 'whole';
  any[1.0] = 'double';
  num k = 1;
  print('${any.length} ${any[1]} ${any[1.0]} ${any[k]} ${any.containsKey(k)}');
  final whole = <int, String>{1: 'a'};
  print('${whole[1.0]} ${whole.containsKey(1.5)}');
  final seen = <double>{0.0, 1.0};
  print('${seen.add(-0.0)} ${seen.contains(-0.0)} ${seen.length}');
}
";

const NUMBERS_PRINTS: &str = "\
one under under 3
true true one
[0.5, 0.0] {0.5: half, 0.0: under}
{Infinity: inf, -Infinity: under, 1e+21: big, 1e-7: small, 100.0: round, 123456789.0: long} inf under big small round
Infinity
-Infinity
2e+21
2e-7
200.0
246913578.0
1 double double double true
a false
false true 2
";

/// Equal numbers are one key, whatever their type and sign.
#[test]
fn equal_numbers_are_one_key() {
    assert_flavored_output("dart_number_keys", "dart", NUMBERS, NUMBERS_PRINTS);
}

const MIXED: &str = r"
void main() {
  final numbered = {1: 'x', 'a': 'y'};
  print('$numbered ${numbered[1]} ${numbered['a']} ${numbered.keys.toList()}');
  final halved = {1.5: 'x', 'a': 'y'};
  print('$halved ${halved['a']} ${halved[1.5]}');
  final counted = {1: 'x', 2.5: 'y'};
  print('$counted ${counted[1]} ${counted[2.5]}');
  final Object key = 2.5;
  final any = <Object, String>{key: 'a', 'b': 'c', 3: 'd', true: 'e'};
  print('$any ${any[key]} ${any[3]} ${any['3']} ${any[true]}');
  final texts = {'1': 'text', 1: 'number', '1.5': 'text', 1.5: 'number'};
  print('$texts ${texts.length} ${texts['1']} ${texts[1]}');
}
";

/// Keys of different types in one literal each stay what they are: a number
/// and its text are two keys.
#[test]
fn keys_of_different_types_stay_apart() {
    assert_flavored_output(
        "dart_mixed_keys",
        "dart",
        MIXED,
        "{1: x, a: y} x y [1, a]\n{1.5: x, a: y} y x\n{1: x, 2.5: y} x y\n\
         {2.5: a, b: c, 3: d, true: e} a d null e\n\
         {1: text, 1: number, 1.5: text, 1.5: number} 4 text number\n",
    );
}
