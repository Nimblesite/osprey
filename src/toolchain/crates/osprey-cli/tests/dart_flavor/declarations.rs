use super::assert_flavored_output;

/// [FLAVOR-DART-LOCAL-DECLARATORS]
#[test]
fn dart_local_declarators_share_types_and_evaluate_in_order() {
    assert_flavored_output(
        "dart_local_declarators",
        "dart",
        r#"
int observe(String label, int value) {
  print(label);
  return value;
}
void main() {
  int first, second;
  first = 7;
  second = first;
  int a = observe('a', second), b = observe('b', a), c;
  c = b;
  final int d = observe('d', c), e = observe('e', d);
  var label = 'label', next = label;
  String? absent, present = next;
  print('$first $second $a $b $c $d $e ${absent ?? "empty"} ${present ?? "missing"}');
}"#,
        "a\nb\nd\ne\n7 7 7 7 7 7 7 empty label\n",
    );
}
