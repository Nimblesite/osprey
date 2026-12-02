//! TDD tests for Dart `State<T>` and `setState(VoidCallback)` lowered via
//! Osprey algebraic effects ([FLAVOR-DART-STATE]).
use osprey_ast::Stmt;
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

#[test]
fn state_subclass_emits_fields_record_effect_and_handler() {
    let parsed = parse_program_with_flavor(COUNTER_STATE_SRC, Flavor::Dart);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let has_effect = parsed
        .program
        .statements
        .iter()
        .any(|s| matches!(s, Stmt::Effect { name, .. } if name == "_CounterState_Effect"));
    assert!(has_effect, "expected generated `_CounterState_Effect`");

    let has_fields_record = parsed
        .program
        .statements
        .iter()
        .any(|s| matches!(s, Stmt::Type { name, .. } if name == "_CounterState_Fields"));
    assert!(
        has_fields_record,
        "expected generated `_CounterState_Fields` record"
    );

    let has_runner = parsed
        .program
        .statements
        .iter()
        .any(|s| matches!(s, Stmt::Function { name, .. } if name == "_CounterState_run"));
    assert!(has_runner, "expected generated `_CounterState_run` handler");
}

#[test]
fn set_state_and_field_mutation_lower_to_effect_performs() {
    let parsed = parse_program_with_flavor(COUNTER_STATE_SRC, Flavor::Dart);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let inc_fn = parsed.program.statements.iter().find_map(|s| match s {
        Stmt::Function { name, body, .. } if name == "_increment" => Some(body),
        _ => None,
    });
    let Some(body) = inc_fn else {
        panic!("expected `_increment` function");
    };
    let debug = format!("{body:?}");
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
    let src = r"
class BookstoreAuth extends ChangeNotifier {
  bool _signedIn = false;
  String? _user;

  void signIn(String name) {
    _signedIn = true;
    _user = name;
  }
}
";
    let parsed = parse_program_with_flavor(src, Flavor::Dart);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let has_effect = parsed
        .program
        .statements
        .iter()
        .any(|s| matches!(s, Stmt::Effect { name, .. } if name == "BookstoreAuth_Effect"));
    assert!(has_effect, "expected generated `BookstoreAuth_Effect`");

    let init_fn = parsed.program.statements.iter().find_map(|s| match s {
        Stmt::Function { name, body, .. } if name == "BookstoreAuth_init" => Some(body),
        _ => None,
    });
    let Some(body) = init_fn else {
        panic!("expected `BookstoreAuth_init`");
    };
    let debug = format!("{body:?}");
    assert!(
        debug.contains("Error"),
        "expected uninitialized `String? _user` to default to null (`Error`), got: {debug}"
    );
}

#[test]
fn local_nested_functions_inside_blocks_parse_cleanly() {
    let src = r"
void main() {
  int doubleIt(int x) {
    return satAdd(x, x);
  }
  int tripleIt(int x) => satAdd(doubleIt(x), x);
  print(tripleIt(4));
}
";
    let parsed = parse_program_with_flavor(src, Flavor::Dart);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
}

#[test]
fn state_with_single_ticker_mixin_dispatches_super_init_and_dispose() {
    let src = r"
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
";
    let parsed = parse_program_with_flavor(src, Flavor::Dart);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let has_ticker_fn = parsed.program.statements.iter().any(
        |s| matches!(s, Stmt::Function { name, .. } if name == "_BooksScreenState_createTicker"),
    );
    assert!(
        has_ticker_fn,
        "expected generated `_BooksScreenState_createTicker`"
    );

    let dispose_fn = parsed.program.statements.iter().find_map(|s| match s {
        Stmt::Function { name, body, .. } if name == "dispose" => Some(body),
        _ => None,
    });
    let Some(body) = dispose_fn else {
        panic!("expected `dispose` function");
    };
    let debug = format!("{body:?}");
    assert!(
        debug.contains("Perform") && debug.contains("dispose"),
        "expected `super.dispose()` to perform `dispose`, got: {debug}"
    );
}
