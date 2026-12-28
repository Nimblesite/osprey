//! Searches that stop where Dart stops ([FLAVOR-DART-CORE], #518).
use super::assert_flavored_output;

const FIRST_MATCH: &str = r"
bool big(int value) {
  print('test $value');
  return value > 1;
}

void main() {
  final xs = [1, 2, 3];
  print(xs.any(big));
  print(xs.every(big));
  print(xs.firstWhere(big));
  print(xs.indexWhere(big));
  print(xs.firstWhere((x) => x > 9, orElse: () => -1));
  print(<int>[].any(big));
  print(<int>[].every(big));
  print(xs.indexOf(3));
  print(xs.indexOf(4));
  print(['a', 'b'].contains('b'));
}
";

/// `any`, `every`, `firstWhere` and `indexWhere` test no item after the answer.
#[test]
fn first_match_run_as_in_dart() {
    assert_flavored_output(
        "dart_first_match",
        "dart",
        FIRST_MATCH,
        concat!(
            "test 1\n", "test 2\n", "true\n", "test 1\n", "false\n", "test 1\n", "test 2\n", "2\n",
            "test 1\n", "test 2\n", "1\n", "-1\n", "false\n", "true\n", "2\n", "-1\n", "true\n",
        ),
    );
}
