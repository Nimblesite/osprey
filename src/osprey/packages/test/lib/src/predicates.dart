// String and collection predicate helpers for `@osprey/test`, separated so
// `package:test/test.dart` can export Dart's `startsWith`/`endsWith`/`contains`
// matchers without shadowing Osprey's built-in string functions.

bool strStartsWith(String actual, String prefix) => startsWith(actual, prefix);

bool strEndsWith(String actual, String suffix) => endsWith(actual, suffix);

bool strContains(String actual, String needle) => contains(actual, needle);
