//! `sort` and `compareTo` without a comparator ([FLAVOR-DART-ORDER], #901).
use super::assert_flavored_output;

const NATURAL_ORDER: &str = r"
class Version implements Comparable<Version> {
  final int major;
  final int minor;
  Version(this.major, this.minor);
  @override
  int compareTo(Version other) =>
      major != other.major ? major.compareTo(other.major) : minor.compareTo(other.minor);
  @override
  String toString() => 'v$major.$minor';
}

void main() {
  final whole = [10, 9, -1, 100];
  whole.sort();
  print(whole);
  final parts = [2.5, -0.5, 10.0];
  parts.sort();
  print(parts);
  final words = ['pear', 'Apple', 'fig', 'figs'];
  words.sort();
  print(words);
  words.sort((a, b) => a.length.compareTo(b.length) != 0
      ? a.length.compareTo(b.length)
      : a.compareTo(b));
  print(words);
  final versions = [Version(1, 10), Version(1, 9), Version(0, 3)];
  versions.sort();
  print(versions.map((v) => v.toString()).toList());
  versions.sort((a, b) => b.compareTo(a));
  print(versions.first.toString());
  print('${1.compareTo(2)} ${2.5.compareTo(2.5)} ${'b'.compareTo('a')}');
}
";

/// Numbers, strings and `Comparable` objects sort by their own order.
#[test]
fn natural_order_run_as_in_dart() {
    assert_flavored_output(
        "dart_natural_order",
        "dart",
        NATURAL_ORDER,
        concat!(
            "[-1, 9, 10, 100]\n",
            "[-0.5, 2.5, 10.0]\n",
            "[Apple, fig, figs, pear]\n",
            "[fig, figs, pear, Apple]\n",
            "[v0.3, v1.9, v1.10]\n",
            "v1.10\n",
            "-1 0 1\n",
        ),
    );
}
