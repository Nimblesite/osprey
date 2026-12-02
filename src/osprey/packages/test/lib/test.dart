// Verbatim Dart `package:test/test.dart` and `package:matcher` surface for
// Dart-flavor Osprey ([FLAVOR-DART-FLUTTER-TEST]).
import 'src/predicates.dart';

/// A typed matcher matching Dart's `package:matcher` `Matcher` contract.
class Matcher<T> {
  final String description;
  final bool Function(T) matches;
  const Matcher(this.description, this.matches);
}

/// Matches a value structurally equal to [expected].
Matcher<T> equals<T>(T expected) => Matcher<T>(
  description: 'equals',
  matches: (actual) => structuralEquals(actual, expected),
);

/// Negates [matcher].
Matcher<T> isNot<T>(Matcher<T> matcher) => Matcher<T>(
  description: 'not(${matcher.description})',
  matches: (actual) => !matcher.matches(actual),
);

/// Matches a [String] starting with [prefix].
Matcher<String> startsWith(String prefix) => Matcher<String>(
  description: 'startsWith($prefix)',
  matches: (actual) => strStartsWith(actual, prefix),
);

/// Matches a [String] ending with [suffix].
Matcher<String> endsWith(String suffix) => Matcher<String>(
  description: 'endsWith($suffix)',
  matches: (actual) => strEndsWith(actual, suffix),
);

/// Matches a [String] containing [needle].
Matcher<String> contains(String needle) => Matcher<String>(
  description: 'contains($needle)',
  matches: (actual) => strContains(actual, needle),
);

/// Matches `true`.
Matcher<bool> get isTrue => Matcher<bool>(
  description: 'isTrue',
  matches: (actual) => actual,
);

/// Matches `false`.
Matcher<bool> get isFalse => Matcher<bool>(
  description: 'isFalse',
  matches: (actual) => !actual,
);

/// Matches an empty list.
Matcher<List<T>> isEmptyList<T>() => Matcher<List<T>>(
  description: 'isEmpty',
  matches: (actual) => listLength(actual) == 0,
);

/// Matches a list of exact [expected] length.
Matcher<List<T>> hasLength<T>(int expected) => Matcher<List<T>>(
  description: 'hasLength($expected)',
  matches: (actual) => listLength(actual) == expected,
);

/// Matches an integer greater than [value].
Matcher<int> greaterThan(int value) => Matcher<int>(
  description: 'greaterThan($value)',
  matches: (actual) => actual > value,
);

/// Matches an integer less than [value].
Matcher<int> lessThan(int value) => Matcher<int>(
  description: 'lessThan($value)',
  matches: (actual) => actual < value,
);

/// Assert that [actual] satisfies [matcher]. Non-`Matcher` arguments are
/// automatically wrapped in `equals(...)` by Dart-flavor lowering, matching
/// `package:matcher`'s `wrapMatcher`.
void expect<T>(T actual, Matcher<T> matcher) {
  if (!matcher.matches(actual)) {
    throw 'Expected: ${matcher.description}';
  }
}

/// Group related tests under [description].
void group(String description, void Function() body) {
  print('GROUP: $description');
  body();
}

/// Execute a single test case and report PASS.
void test(String description, void Function() body) {
  body();
  print('PASS: $description');
}
