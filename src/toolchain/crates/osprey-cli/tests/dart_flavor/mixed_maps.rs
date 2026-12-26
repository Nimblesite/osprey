//! A map literal whose values are of different types
//! ([FLAVOR-DART-MAP-ELEMENTS], #918).
use super::assert_flavored_output;

/// A value of each type, and what `print` shows for it.
const VALUES: [(&str, &str); 5] = [
    ("1", "1"),
    ("2.5", "2.5"),
    ("true", "true"),
    ("'t'", "t"),
    ("[3]", "[3]"),
];

/// Every pair of value types in a map declared with `declared`: each value is
/// read, and then replaced by the other one.
fn assert_pairs(name: &str, declared: &str) {
    let pairs: Vec<_> = VALUES
        .iter()
        .flat_map(|first| VALUES.iter().map(move |second| (first, second)))
        .enumerate()
        .collect();
    let functions = pairs.iter().map(|(at, ((first, _), (second, _)))| {
        format!(
            "void pair{at}() {{ {declared} m = {{'a': {first}, 'b': {second}}};
  print(m['a']); print(m['b']); print(m);
  m['a'] = {second}; m['b'] = {first}; print(m['a']); print(m); }}\n"
        )
    });
    let calls = (0..pairs.len()).map(|at| format!("pair{at}(); "));
    let source = format!(
        "{}void main() {{ {}}}\n",
        functions.collect::<String>(),
        calls.collect::<String>()
    );
    let expected = pairs.iter().map(|(_, ((_, first), (_, second)))| {
        format!(
            "{first}\n{second}\n{{a: {first}, b: {second}}}\n{second}\n{{a: {second}, b: {first}}}\n"
        )
    });
    assert_flavored_output(
        &format!("dart_mixed_map_{name}"),
        "dart",
        &source,
        &expected.collect::<String>(),
    );
}

#[test]
fn an_inferred_map_holds_every_pair_of_value_types() {
    assert_pairs("inferred", "final");
}

#[test]
fn a_dynamic_map_holds_every_pair_of_value_types() {
    assert_pairs("dynamic", "Map<String, dynamic>");
}

#[test]
fn an_object_map_holds_every_pair_of_value_types() {
    assert_pairs("object", "Map<String, Object>");
}
