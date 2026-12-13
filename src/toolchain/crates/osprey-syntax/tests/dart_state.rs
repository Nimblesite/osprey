//! TDD tests for Dart `State<T>` and `setState(VoidCallback)` lowered via
//! Osprey algebraic effects ([FLAVOR-DART-STATE]).
use osprey_ast::{Program, Stmt};
use osprey_syntax::{parse_program_with_flavor, Flavor};

const COUNTER_STATE_SRC: &str = r"
class Counter {
  final String title;
  const Counter({required this.title});
}

class _CounterState extends State<Counter> {
  int _counter = 0;
  bool _dark = false;

  void _increment() {
    setState(() {
      _counter++;
    });
  }

  void _addFive() {
    setState(() {
      _counter += 5;
      _dark = !_dark;
    });
  }

  String describe() {
    return '${widget.title}:$_counter:$_dark';
  }
}
";

fn parse_dart(src: &str) -> Program {
    let parsed = parse_program_with_flavor(src, Flavor::Dart);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    parsed.program
}

fn fn_body_debug(program: &Program, target: &str) -> String {
    let found = program.statements.iter().find_map(|s| match s {
        Stmt::Function { name, body, .. } if name == target => Some(body),
        _ => None,
    });
    assert!(found.is_some(), "expected `{target}` function");
    found.map_or_else(String::new, |body| format!("{body:?}"))
}

fn fn_names(program: &Program) -> Vec<&str> {
    program
        .statements
        .iter()
        .filter_map(|s| match s {
            Stmt::Function { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

fn assert_has_effect(program: &Program, expected: &str) {
    assert!(
        program
            .statements
            .iter()
            .any(|s| matches!(s, Stmt::Effect { name, .. } if name == expected)),
        "expected generated `{expected}`"
    );
}

#[test]
fn state_subclass_emits_fields_record_effect_and_handler() {
    let program = parse_dart(COUNTER_STATE_SRC);
    assert_has_effect(&program, "_CounterState_Effect");
    assert!(
        program
            .statements
            .iter()
            .any(|s| matches!(s, Stmt::Type { name, .. } if name == "_CounterState_Fields")),
        "expected generated `_CounterState_Fields` record"
    );
    assert!(
        fn_names(&program).contains(&"_CounterState_run"),
        "expected generated `_CounterState_run` handler"
    );
}

#[test]
fn set_state_and_field_mutation_lower_to_effect_performs() {
    let parsed = parse_dart(COUNTER_STATE_SRC);
    let debug = fn_body_debug(&parsed, "_increment");
    assert!(
        debug.contains("Perform") && debug.contains("_CounterState_Effect"),
        "expected `_increment` to perform `_CounterState_Effect`, got: {debug}"
    );
    assert!(
        debug.contains("markDirty"),
        "expected `setState` to perform `markDirty`, got: {debug}"
    );
}

#[test]
fn change_notifier_emits_effect_and_nullable_field_defaults_to_null() {
    let parsed = parse_dart(
        r"
class BookstoreAuth extends ChangeNotifier {
  bool _signedIn = false;
  String? _user;

  void signIn(String name) {
    _signedIn = true;
    _user = name;
  }
}
",
    );
    assert_has_effect(&parsed, "BookstoreAuth_Effect");
    let debug = fn_body_debug(&parsed, "BookstoreAuth_init");
    assert!(
        debug.contains(r#"FieldAssignment { name: "_user", value: Identifier("None") }"#),
        "expected uninitialized `String? _user` to default to null (`None`), got: {debug}"
    );
}

/// Bookstore's `BookstoreAuth` verbatim: a `ChangeNotifier` keeps its fields
/// in its effect handler, so no `==` dispatch reaches its `operator ==`
/// ([FLAVOR-DART-EQUALITY]). The override is not lowered; `hashCode`,
/// `signIn` and `signOut` still are.
#[test]
fn change_notifier_equality_override_is_not_lowered_and_raises_no_error() {
    let parsed = parse_dart(
        r"
class BookstoreAuth extends ChangeNotifier {
  bool _signedIn = false;

  bool get signedIn => _signedIn;

  void signOut() {
    _signedIn = false;
    notifyListeners();
  }

  void signIn(String username, String password) {
    _signedIn = true;
    notifyListeners();
  }

  @override
  bool operator ==(Object other) =>
      other is BookstoreAuth && other._signedIn == _signedIn;

  @override
  int get hashCode => _signedIn.hashCode;
}
",
    );
    let functions = fn_names(&parsed);
    assert!(!functions.contains(&"operator =="), "{functions:?}");
    for lowered in [
        "hashCode",
        "signedIn",
        "signIn",
        "signOut",
        "BookstoreAuth_init",
    ] {
        assert!(
            functions.contains(&lowered),
            "missing `{lowered}` in {functions:?}"
        );
    }
}

/// A static method of a `ChangeNotifier` or `State` class is
/// `ClassName_method`, as `BookstoreAuth.of(context)` calls it.
#[test]
fn change_notifier_static_methods_are_class_scoped() {
    let parsed = parse_dart(
        r"
class BookstoreAuth extends ChangeNotifier {
  bool _signedIn = false;
  bool get signedIn => _signedIn;
  static int answer(int x) => x + 1;
}
int probe() => BookstoreAuth.answer(41);
",
    );
    let functions = fn_names(&parsed);
    assert!(functions.contains(&"BookstoreAuth_answer"), "{functions:?}");
    assert!(!functions.contains(&"answer"), "{functions:?}");
    assert!(functions.contains(&"signedIn"), "{functions:?}");
}

#[test]
fn local_nested_functions_inside_blocks_parse_cleanly() {
    drop(parse_dart(
        r"
void main() {
  int doubleIt(int x) {
    return satAdd(x, x);
  }
  int tripleIt(int x) => satAdd(doubleIt(x), x);
  print(tripleIt(4));
}
",
    ));
}

#[test]
fn state_with_single_ticker_mixin_dispatches_super_init_and_dispose() {
    let parsed = parse_dart(
        r"
class BooksScreen {
  final int selectedIndex;
  const BooksScreen({required this.selectedIndex});
}

class _BooksScreenState extends State<BooksScreen>
    with SingleTickerProviderStateMixin {
  int _index = 0;

  @override
  void initState() {
    super.initState();
    _index = widget.selectedIndex;
  }

  @override
  void dispose() {
    super.dispose();
  }
}
",
    );
    assert!(
        fn_names(&parsed).contains(&"_BooksScreenState_createTicker"),
        "expected generated `_BooksScreenState_createTicker`"
    );
    let debug = fn_body_debug(&parsed, "dispose");
    assert!(
        debug.contains("Perform") && debug.contains("dispose"),
        "expected `super.dispose()` to perform `dispose`, got: {debug}"
    );
}
