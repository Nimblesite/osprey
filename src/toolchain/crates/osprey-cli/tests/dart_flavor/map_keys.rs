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
