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
    let mut functions = String::new();
    let mut calls = String::new();
    let mut expected = String::new();
    for (left, (first, shown)) in VALUES.iter().enumerate() {
        for (right, (second, other)) in VALUES.iter().enumerate() {
            functions += &format!(
                "void pair{left}{right}() {{ {declared} m = {{'a': {first}, 'b': {second}}};
  print(m['a']); print(m['b']); print(m);
  m['a'] = {second}; m['b'] = {first}; print(m['a']); print(m); }}\n"
            );
            calls += &format!("pair{left}{right}(); ");
            expected += &format!(
                "{shown}\n{other}\n{{a: {shown}, b: {other}}}\n{other}\n{{a: {other}, b: {shown}}}\n"
            );
        }
    }
    let source = format!("{functions}void main() {{ {calls}}}\n");
    assert_flavored_output(
        &format!("dart_mixed_map_{name}"),
        "dart",
        &source,
        &expected,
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
