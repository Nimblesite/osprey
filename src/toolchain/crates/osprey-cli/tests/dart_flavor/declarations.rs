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

/// [FLAVOR-DART-INDEX-CASCADE]
#[test]
fn dart_indexed_cascades_keep_the_receiver_and_evaluate_indices_once() {
    assert_flavored_output(
        "dart_indexed_cascades",
        "dart",
        r"
List<List<int>> makeRows() {
  print('receiver');
  return [[7, 8], [9]];
}
List<List<int>> observeRows(List<List<int>> rows) =>
  rows..[index('expression row', 0)];
int index(String label, int value) {
  print(label);
  return value;
}
void main() {
  final List<List<int>> rows = makeRows()
    ..[index('row', 0)][index('column', 1)]
    ..[index('second row', 1)];
  final List<List<int>> fromExpression = observeRows(rows);
  print(fromExpression[0][0]);
  final missing = rows
    ..[index('bad row', 3)];
  print('unreachable');
}",
        "receiver\nrow\ncolumn\nsecond row\nexpression row\n7\nbad row\nUnhandled exception:\nList index out of range\n",
    );

    let result = super::effect_execution::execute(
        "dart_indexed_cascade_write",
        "dart",
        "void main() { final List<int> values = [7]..[0] = 9; print(values); }",
        "gc",
    );
    assert!(result.is_ok(), "{result:?}");
    let Ok(output) = result else { return };
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && stderr.contains("indexed cascade writes"),
        "{stderr}"
    );
}
