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
    let src = r"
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
";
    let parsed = parse(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.flavor, Flavor::Dart);
    assert_ne!(parsed.program.statements.len(), 0);
}

#[test]
fn dart_parses_static_module_and_named_constructors() {
    let src = r"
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
";
    let parsed = parse(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
}

/// The lowered program's debug form with every source position removed.
fn unpositioned(program: &osprey_ast::Program) -> String {
    let text = format!("{program:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once("Position {") {
        out.push_str(before);
        rest = after.split_once('}').map_or("", |(_, tail)| tail);
    }
    out.push_str(rest);
    out
}

/// [FLAVOR-DART-ASYNC] `async` bodies, `await` operands and `Future<T>` return
/// types lower exactly as their synchronous spelling: Osprey has no futures, so
/// every awaited call already completed. Each async source pads its synchronous
/// twin, so the two lowered programs must be identical apart from positions.
#[test]
fn dart_async_await_and_future_lower_as_synchronous_code() {
    let pairs = [
        (
            "int g() => 1;\nFuture<int> f() async { final x = await g(); return x; }\nvoid main() { print(f()); }",
            "int g() => 1;\n       int  f()       { final x =       g(); return x; }\nvoid main() { print(f()); }",
        ),
        (
            "int g() => 1;\nint run(int Function(int) cb) => cb(2);\nvoid main() { print(run((int t) async { await g(); return t; })); }",
            "int g() => 1;\nint run(int Function(int) cb) => cb(2);\nvoid main() { print(run((int t)       {       g(); return t; })); }",
        ),
        (
            "int g() => 1;\nFuture<void> f() async => await g();\nvoid main() { f(); }",
            "int g() => 1;\n       void  f()       =>       g();\nvoid main() { f(); }",
        ),
        (
            "int g(int a) => a;\nvoid main() { final y = await g(await g(3)); print(y); }",
            "int g(int a) => a;\nvoid main() { final y =       g(      g(3)); print(y); }",
        ),
    ];
    for (async_src, sync_src) in pairs {
        let (with_async, without) = (parse(async_src), parse(sync_src));
        assert!(
            with_async.errors.is_empty(),
            "{async_src}: {:?}",
            with_async.errors
        );
        assert!(
            without.errors.is_empty(),
            "{sync_src}: {:?}",
            without.errors
        );
        assert_eq!(
            unpositioned(&with_async.program),
            unpositioned(&without.program),
            "{async_src}"
        );
    }
    // `await` and `async` stay ordinary identifiers where they name a value.
    let names = parse("int await = 1;\nint async = 2;\nvoid main() { print(await + async); }");
    assert!(names.errors.is_empty(), "{:?}", names.errors);
}

#[test]
fn dart_rejects_unterminated_string_and_deep_nesting() {
    let bad = parse("void main() { final s = 'unterminated; }");
    assert_ne!(bad.errors.len(), 0);

    let deep = format!(
        "void main() {{ final x = {}1{}; }}",
        "(".repeat(600),
        ")".repeat(600)
    );
    let nested = parse(&deep);
    assert!(nested
        .errors
        .iter()
        .any(|e| e.message.contains("nested too deeply")));
}

#[test]
fn builtin_identifiers_parse_as_primary_expressions() {
    let source = r"
void main() {
  final library = 1;
  final get = 2;
  final factory = 3;
  final result = library + get + factory;
  print(result);
}
";
    let parsed = parse_program_with_flavor(source, Flavor::Dart);
    assert!(
        parsed.errors.is_empty(),
        "unexpected parse errors: {:?}",
        parsed.errors
    );
}

/// Line and column of every mistake, as the Dart SDK 3.14.5 reports them. It
/// counts columns from 1.
#[test]
fn a_mistake_inside_a_text_is_reported_where_it_stands() {
    let source = r"void main() {
  final a = 1;
  print('x ${a +} y');
  print('''é
 ${[1,
   a.b.}
''');
  print('${'${*}'}');
  print('a ${} b');
}
";
    let mut found: Vec<_> = parse(source)
        .errors
        .iter()
        .map(|error| (error.position.line, error.position.column + 1))
        .collect();
    found.dedup();
    assert_eq!(found, [(3, 17), (6, 8), (8, 15), (9, 14)]);
}
