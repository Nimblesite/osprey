//! A file whose closure writes a local keeps its header directives
//! ([FLAVOR-DART-LOCAL-SLOTS]): the slot class the file is given is not one of
//! its written declarations, so the comments above the first of those are
//! still the file's header.
use super::assert_dart_project;

/// Each library is named by its header and imports its neighbour by a relative
/// path, as a ported package's files do. The closure-written locals are an
/// `int`, a `double`, a `String`, a `bool` and a map, in a method, a top-level
/// function and a static method.
#[test]
fn a_library_with_a_closure_written_local_keeps_its_namespace_and_module(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "dart_slot_headers",
        FILES,
        "6 3\n2.5\na,b\ntrue\n10 20 2\n3\n",
    )
}

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "slot_headers"
source_roots = ["lib"]
dart_sources = ["lib/base_lib.dart", "lib/tally_lib.dart", "lib/main.dart"]
default_namespace = "slot_headers"
entry = "lib/main.dart"
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/base_lib.dart",
        r"// Copyright of the original authors.
//
// osprey: namespace=pkg
// osprey: module=BaseLib

/// Doubles [n].
int twice(int n) => n * 2;
",
    ),
    (
        "lib/tally_lib.dart",
        r"// Copyright of the original authors.
//
// Modified for Osprey: each change is marked.
// osprey: namespace=pkg
// osprey: module=TallyLib

// A note that is not a directive, above the import.

import 'base_lib.dart';

/// Sums and counts.
class Tally {
  /// The values.
  final List<int> values;

  /// A tally of [values].
  const Tally(this.values);

  /// The sum and the count, written by one closure.
  String sumAndCount() {
    var sum = 0;
    var count = 0;
    values.forEach((int value) {
      sum = sum + value;
      count = count + 1;
    });
    return '$sum $count';
  }

  /// Half the doubled sum, written by a closure.
  static double half(List<int> values) {
    var total = 0.0;
    values.forEach((int value) {
      total = total + twice(value) / 4;
    });
    return total;
  }
}

/// The labels joined, the last one seen and whether any was seen.
String joined(List<String> labels) {
  var out = '';
  var seen = false;
  labels.forEach((String label) {
    out = seen ? '$out,$label' : label;
    seen = true;
  });
  return '$out\n$seen';
}

/// Each index mapped to ten times itself.
Map<int, int> tens(List<int> keys) {
  var cache = <int, int>{};
  keys.forEach((int key) => cache[key] = key * 10);
  return cache;
}
",
    ),
    (
        "lib/main.dart",
        r"import 'package:pkg/tally_lib.dart';
import 'package:pkg/base_lib.dart';

void main() {
  print(Tally([1, 2, 3]).sumAndCount());
  print(Tally.half([2, 3]));
  print(joined(['a', 'b']));
  final byKey = tens([1, 2]);
  print('${byKey[1]} ${byKey[2]} ${byKey.length}');
  var calls = 0;
  [1, 2, 3].forEach((int _) {
    calls = calls + 1;
  });
  print(twice(calls) ~/ 2);
}
",
    ),
];
