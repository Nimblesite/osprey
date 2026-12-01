//! Dart flavor frontend tests ([FLAVOR-DART-SELECT], [FLAVOR-DART-CST],
//! [FLAVOR-DART-CLASSES], [FLAVOR-DART-CONTROL]).
use osprey_syntax::{parse_program_with_flavor, resolve_flavor, Flavor};

fn parse(source: &str) -> osprey_syntax::Parsed {
    parse_program_with_flavor(source, Flavor::Dart)
}

#[test]
fn dart_flavor_selection_and_conflict() {
    assert_eq!(Flavor::Dart.to_string(), "dart");
    assert_eq!("dart".parse(), Ok(Flavor::Dart));
    assert_eq!(resolve_flavor(None, "app.dart", ""), Ok(Flavor::Dart));
    assert_eq!(
        resolve_flavor(None, "app.osp", "// osprey: flavor=dart\nvoid main() {}"),
        Err("app.osp: flavor marker (flavor=dart) and file extension (flavor=default) disagree; make them agree or pass --flavor to override".to_owned())
    );
    assert_eq!(
        resolve_flavor(Some(Flavor::Dart), "app.osp", "// osprey: flavor=dart\n"),
        Ok(Flavor::Dart)
    );
}

#[test]
fn dart_parses_sealed_widgets_enums_and_interpolation() {
    let src = r#"
// osprey: namespace=flutter_demo
import 'package:flutter/material.dart';

enum MainAxisAlignment { start, center, end }

sealed class Widget {}

class Text extends Widget {
  final String data;
  const Text(this.data);
}

class Column extends Widget {
  final MainAxisAlignment alignment;
  final List<Widget> children;
  const Column({this.alignment = MainAxisAlignment.start, required this.children});
}

String describe(Widget w) {
  return switch (w) {
    Text(data: final s) => 'Text($s)',
    Column(children: final xs) => 'Column(${xs.length})',
  };
}

void main() {
  final count = 1;
  final w = Column(children: [const Text('Count: $count')]);
  print(describe(w));
}
"#;
    let parsed = parse(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.flavor, Flavor::Dart);
    assert!(!parsed.program.statements.is_empty());
}

#[test]
fn dart_parses_static_module_and_named_constructors() {
    let src = r#"
class Icons {
  static const String add = 'add';
  static const String remove = 'remove';
}

class EdgeInsets {
  final double left;
  final double top;
  final double right;
  final double bottom;
  const EdgeInsets(this.left, this.top, this.right, this.bottom);
  factory EdgeInsets.all(double value) => EdgeInsets(value, value, value, value);
}

void main() {
  final pad = EdgeInsets.all(8.0);
  print(Icons.add);
  print('${pad.left}');
}
"#;
    let parsed = parse(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
}

#[test]
fn dart_rejects_unterminated_string_and_deep_nesting() {
    let bad = parse("void main() { final s = 'unterminated; }");
    assert!(!bad.errors.is_empty());

    let deep = format!(
        "void main() {{ final x = {}1{}; }}",
        "(".repeat(600),
        ")".repeat(600)
    );
    let nested = parse(&deep);
    assert!(nested
        .errors
        .iter()
        .any(|e| e.message.contains("nesting limit")));
}
