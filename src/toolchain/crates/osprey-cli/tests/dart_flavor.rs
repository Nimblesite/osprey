//! Dart flavor programs compiled and run end to end under GC and ARC.
//! Implements [FLAVOR-DART-NULLABLE].

#[path = "dart_flavor/arguments_in_turn.rs"]
mod arguments_in_turn;
#[path = "dart_flavor/arithmetic.rs"]
mod arithmetic;
#[path = "dart_flavor/block_scopes.rs"]
mod block_scopes;
#[path = "dart_flavor/calls_in_catch.rs"]
mod calls_in_catch;
#[path = "dart_flavor/casts.rs"]
mod casts;
#[path = "dart_flavor/caught_by_class.rs"]
mod caught_by_class;
#[path = "dart_flavor/chosen_values.rs"]
mod chosen_values;
#[path = "dart_flavor/closure_reads.rs"]
mod closure_reads;
#[path = "dart_flavor/collection_aliases.rs"]
mod collection_aliases;
#[path = "dart_flavor/collection_writes.rs"]
mod collection_writes;
#[path = "dart_flavor/collections.rs"]
mod collections;
#[path = "dart_flavor/computed_places.rs"]
mod computed_places;
#[path = "dart_flavor/condition_writes.rs"]
mod condition_writes;
#[path = "dart_flavor/constant_collections.rs"]
mod constant_collections;
#[path = "dart_flavor/constructor_values.rs"]
mod constructor_values;
#[path = "dart_flavor/constructor_writes.rs"]
mod constructor_writes;
#[path = "dart_flavor/core_library.rs"]
mod core_library;
#[path = "dart_flavor/core_refusals.rs"]
mod core_refusals;
#[path = "dart_flavor/core_values.rs"]
mod core_values;
#[path = "dart_flavor/declarations.rs"]
mod declarations;
#[path = "dart_flavor/declared_values.rs"]
mod declared_values;
#[path = "dart_flavor/double_places.rs"]
mod double_places;
#[path = "dart_flavor/dropped_values.rs"]
mod dropped_values;
#[path = "common/effect_execution.rs"]
mod effect_execution;
#[path = "dart_flavor/equality.rs"]
mod equality;
#[path = "dart_flavor/equality_held.rs"]
mod equality_held;
#[path = "dart_flavor/equality_operands.rs"]
mod equality_operands;
#[path = "dart_flavor/erased_matrix.rs"]
mod erased_matrix;
#[path = "dart_flavor/erased_null.rs"]
mod erased_null;
#[path = "dart_flavor/erased_tests.rs"]
mod erased_tests;
#[path = "dart_flavor/exception_writes.rs"]
mod exception_writes;
#[path = "dart_flavor/exceptions.rs"]
mod exceptions;
#[path = "dart_flavor/expression_writes.rs"]
mod expression_writes;
#[path = "dart_flavor/fallbacks.rs"]
mod fallbacks;
#[path = "dart_flavor/field_calls.rs"]
mod field_calls;
#[path = "dart_flavor/field_core_names.rs"]
mod field_core_names;
#[path = "dart_flavor/finally_exits.rs"]
mod finally_exits;
#[path = "dart_flavor/first_match.rs"]
mod first_match;
#[path = "dart_flavor/fresh_cascade.rs"]
mod fresh_cascade;
#[path = "dart_flavor/generic_vtable.rs"]
mod generic_vtable;
#[path = "dart_flavor/held_nulls.rs"]
mod held_nulls;
#[path = "dart_flavor/imperative.rs"]
mod imperative;
#[path = "dart_flavor/interpolated_code.rs"]
mod interpolated_code;
#[path = "dart_flavor/kept_functions.rs"]
mod kept_functions;
#[path = "dart_flavor/late_initializers.rs"]
mod late_initializers;
#[path = "dart_flavor/late_locals.rs"]
mod late_locals;
#[path = "dart_flavor/late_members.rs"]
mod late_members;
#[path = "dart_flavor/lazy_code.rs"]
mod lazy_code;
#[path = "dart_flavor/local_slots.rs"]
mod local_slots;
#[path = "dart_flavor/long_texts.rs"]
mod long_texts;
#[path = "dart_flavor/map_keys.rs"]
mod map_keys;
#[path = "dart_flavor/map_order.rs"]
mod map_order;
#[path = "dart_flavor/map_puts.rs"]
mod map_puts;
#[path = "dart_flavor/mapped_lists.rs"]
mod mapped_lists;
#[path = "dart_flavor/mixed_maps.rs"]
mod mixed_maps;
#[path = "dart_flavor/mutable_store.rs"]
mod mutable_store;
#[path = "dart_flavor/named_arguments.rs"]
mod named_arguments;
#[path = "dart_flavor/named_collections.rs"]
mod named_collections;
#[path = "dart_flavor/nested_loops.rs"]
mod nested_loops;
#[path = "dart_flavor/nested_writes.rs"]
mod nested_writes;
#[path = "dart_flavor/nullable_text.rs"]
mod nullable_text;
#[path = "dart_flavor/number_texts.rs"]
mod number_texts;
#[path = "dart_flavor/operand_writes.rs"]
mod operand_writes;
#[path = "dart_flavor/ordering.rs"]
mod ordering;
#[path = "dart_flavor/own_core_names.rs"]
mod own_core_names;
#[path = "dart_flavor/own_errors.rs"]
mod own_errors;
#[path = "dart_flavor/private_names.rs"]
mod private_names;
#[path = "dart_flavor/read_order.rs"]
mod read_order;
#[path = "dart_flavor/set_adds.rs"]
mod set_adds;
#[path = "dart_flavor/shadowed_locals.rs"]
mod shadowed_locals;
#[path = "dart_flavor/shared_collections.rs"]
mod shared_collections;
#[path = "dart_flavor/shown_objects.rs"]
mod shown_objects;
#[path = "dart_flavor/shown_values.rs"]
mod shown_values;
#[path = "dart_flavor/slot_headers.rs"]
mod slot_headers;
#[path = "dart_flavor/state.rs"]
mod state;
#[path = "dart_flavor/string_buffers.rs"]
mod string_buffers;
#[path = "dart_flavor/super_calls.rs"]
mod super_calls;
#[path = "dart_flavor/super_values.rs"]
mod super_values;
#[path = "dart_flavor/text_escapes.rs"]
mod text_escapes;
#[path = "dart_flavor/text_units.rs"]
mod text_units;
#[path = "dart_flavor/thrown.rs"]
mod thrown;
#[path = "dart_flavor/thrown_classes.rs"]
mod thrown_classes;
#[path = "dart_flavor/thrown_objects.rs"]
mod thrown_objects;
#[path = "dart_flavor/try_closures.rs"]
mod try_closures;
#[path = "dart_flavor/try_writes.rs"]
mod try_writes;
#[path = "dart_flavor/unset_locals.rs"]
mod unset_locals;
#[path = "dart_flavor/void_arrow_callbacks.rs"]
mod void_arrow_callbacks;
#[path = "dart_flavor/whole_numbers.rs"]
mod whole_numbers;
#[path = "dart_flavor/write_order.rs"]
mod write_order;
#[path = "dart_flavor/written_maps.rs"]
mod written_maps;

use effect_execution::assert_flavored_output;

pub(crate) fn run_dart_project(
    name: &str,
    files: &[(&str, &str)],
) -> Result<Vec<(&'static str, std::process::Output)>, Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("{name}_{}", std::process::id()));
    for (path, source) in files {
        let full = root.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(full, source)?;
    }
    let runs = ["gc", "arc"].map(|memory| (memory, effect_execution::execute_path(&root, memory)));
    std::fs::remove_dir_all(&root)?;
    runs.into_iter()
        .map(|(memory, run)| Ok((memory, run?)))
        .collect()
}

/// What the compiler does with `source` when it is given `args`.
pub(crate) fn compile(
    name: &str,
    source: &str,
    args: &[&str],
) -> std::io::Result<std::process::Output> {
    let path = std::env::temp_dir().join(format!("{name}_{}.dart", std::process::id()));
    std::fs::write(&path, source)?;
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&path)
        .args(args)
        .output();
    std::fs::remove_file(&path)?;
    ran
}

/// What `--check` says of `source`, which it must refuse.
pub(crate) fn refused_errors(name: &str, source: &str) -> std::io::Result<String> {
    let checked = compile(name, source, &["--check"])?;
    let errors = String::from_utf8_lossy(&checked.stderr).into_owned();
    assert!(!checked.status.success(), "accepted {name}: {errors}");
    Ok(errors)
}

pub(crate) fn assert_dart_project(
    name: &str,
    files: &[(&str, &str)],
    expected: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    for (memory, run) in run_dart_project(name, files)? {
        effect_execution::assert_run(&run, expected, memory, memory);
    }
    Ok(())
}

#[test]
fn explicit_instance_method_type_argument_constrains_the_value() {
    let source = r"
class Context {
  final int id;
  const Context(this.id);
  T lookup<T>(T fallback) => fallback;
}
void main() {
  final context = Context(1);
  print(context.lookup<int>('wrong'));
}";
    assert_flavored_output(
        "dart_lookup_valid",
        "dart",
        &source.replace("'wrong'", "42"),
        "42\n",
    );
    let result = effect_execution::execute("dart_lookup_type_argument", "dart", source, "gc");
    assert!(result.is_ok(), "{result:?}");
    let Ok(output) = result else { return };
    assert!(
        !output.status.success(),
        "accepted String as an explicit int"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("The types `int` and `string` do not match"),
        "{stderr}"
    );
}

/// Flutter's public API passes `null` for an absent value and a plain `T`
/// wherever `T?` is expected: an omitted nullable named parameter is `null`,
/// `??` falls back, `== null`/`!= null` test presence, and a nullable callback
/// is present only when one was passed.
#[test]
fn nullable_types_accept_plain_values_null_and_omitted_parameters() {
    assert_flavored_output(
        "dart_nullable",
        "dart",
        r"
class Button {
  final String label;
  final String? tooltip;
  final void Function()? onPressed;
  const Button(this.label, {this.tooltip, this.onPressed});
}

String describe(Button b) {
  final tip = b.tooltip ?? 'no tooltip';
  final state = b.onPressed == null ? 'disabled' : 'enabled';
  return '${b.label}: $tip, $state';
}

String greet(String? name) => 'hello ${name ?? 'stranger'}';

class Author {
  final String name;
  final String? bio;
  const Author(this.name, {this.bio});
}

class Book {
  final String title;
  final Author? author;
  const Book(this.title, {this.author});
}

class Review {
  final Author by;
  const Review(this.by);
}

String? pick(bool b) => b ? 'picked' : null;
String? pickLater(bool b) => b ? null : 'later';

String? lookup(String key) {
  if (key == 'b') {
    return 'bravo';
  }
  return null;
}

void main() {
  print(describe(Button('Save')));
  print(describe(Button('Open', tooltip: 'Open a file', onPressed: () {})));
  print(describe(Button('Close', tooltip: null)));
  final String? missing = null;
  final String? present = 'Ada';
  print(missing ?? 'fallback');
  print(present ?? 'fallback');
  print('${missing == null} ${present == null} ${missing != null} ${present != null}');
  print(greet('Grace'));
  print(greet(null));
  print('${pick(true) ?? 'none'} ${pick(false) ?? 'none'} ${pickLater(true) ?? 'none'} ${pickLater(false) ?? 'none'}');
  print('${lookup('b') ?? 'missing'} ${lookup('z') ?? 'missing'}');
  final Book? some = Book('Dune', author: Author('Herbert', bio: 'SF'));
  final Book? anonymous = Book('Beowulf');
  final Book? nothing = null;
  print(some?.title ?? 'no book');
  print(nothing?.title ?? 'no book');
  print(some?.author?.name ?? 'no author');
  print(anonymous?.author?.name ?? 'no author');
  print(nothing?.author?.name ?? 'no author');
  print(some?.author?.bio ?? 'no bio');
  final Review? review = Review(Author('Ann'));
  final Review? unreviewed = null;
  print(review?.by.name ?? 'unreviewed');
  print(unreviewed?.by.name ?? 'unreviewed');
  print('${review?.by.name == null} ${unreviewed?.by.name == null} ${review?.by.bio == null}');
}
",
        "Save: no tooltip, disabled\nOpen: Open a file, enabled\nClose: no tooltip, disabled\nfallback\nAda\ntrue false false true\nhello Grace\nhello stranger\npicked none none later\nbravo missing\nDune\nno book\nHerbert\nno author\nno author\nSF\nAnn\nunreviewed\nfalse true true\n",
    );
}

/// A stored callback may print in a program with no Dart runtime effect, and
/// in one with a runtime effect (a null check). 0.46.2 refused the first with
/// "allows only the effects ![], but the stored function uses print".
#[test]
fn stored_callbacks_may_print_with_and_without_runtime_effects() {
    let button = r"
class Button {
  final void Function() onTap;
  final int Function(int)? onCount;
  const Button({required this.onTap, this.onCount});
}

void press(Button b) {
  b.onTap();
  final count = b.onCount;
  print(count != null ? count(20) : -1);
}
";
    let quiet_main = r"
void main() {
  final b = Button(onTap: () { print('tap'); });
  b.onTap();
  press(b);
  press(Button(onTap: () => print('arrow'), onCount: (n) { print('count'); return n + 1; }));
}
";
    let throwing_main = r"
int need(int? v) => v!;

void main() {
  final b = Button(onTap: () { print('tap'); }, onCount: (n) => need(n) * 2);
  press(b);
  print(need(3));
}
";
    assert_flavored_output(
        "dart_printing_callbacks",
        "dart",
        &format!("{button}{quiet_main}"),
        "tap\ntap\n-1\narrow\ncount\n21\n",
    );
    assert_flavored_output(
        "dart_printing_callbacks_throwing",
        "dart",
        &format!("{button}{throwing_main}"),
        "tap\n40\n3\n",
    );
}

/// Flutter `StatelessWidget` subclasses lower to `Widget::Stateless` with
/// statically verified build closures under both GC and ARC ([FLAVOR-DART-SUBCLASS]).
/// The call through `Stateless.build` is tracked even in a program with no
/// runtime effect of its own (#711).
#[test]
fn stateless_widget_subclass_builds_under_gc_and_arc() {
    assert_flavored_output(
        "dart_stateless_widget",
        "dart",
        r"
class BuildContext {
  final int depth;
  const BuildContext(this.depth);
}

sealed class Widget {}

class Text extends Widget {
  final String data;
  const Text(this.data);
}

class Stateless extends Widget {
  final String typeName;
  final Widget Function(BuildContext) build;
  const Stateless(this.typeName, this.build);
}

abstract class StatelessWidget extends Widget {
  Widget build(BuildContext context);
}

class Greeting extends StatelessWidget {
  final String who;
  const Greeting({required this.who});

  @override
  Widget build(BuildContext context) {
    return Text('Hello $who (${context.depth})');
  }
}

String renderText(Widget w, BuildContext ctx) {
  return switch (w) {
    Text(data: final s) => s,
    Stateless(typeName: _, build: final b) => renderText(b(ctx), ctx),
  };
}

void main() {
  final w = Greeting(who: 'Flutter');
  print(renderText(w, BuildContext(depth: 1)));
}
",
        "Hello Flutter (1)\n",
    );
}

/// `e!` yields the value of a non-null `e` at any type, including inside a
/// generic function; on `null` it raises Dart's uncaught null-check error,
/// which `main` reports and stops at, never running the rest of the program
/// ([FLAVOR-DART-NULL-CHECK]).
#[test]
fn null_check_yields_the_value_or_stops_with_dart_uncaught_error() {
    assert_flavored_output(
        "dart_null_check",
        "dart",
        r"
class Author {
  final String name;
  const Author(this.name);
}

class Book {
  final String title;
  final Author? author;
  const Book(this.title, {this.author});
}

String titleOf(Book? book) => book!.title;
String authorOf(Book book) => book.author!.name;
T first<T>(T? value) => value!;

void main() {
  final Book? dune = Book('Dune', author: Author('Herbert'));
  print(titleOf(dune));
  print(authorOf(dune!));
  print(first('generic'));
  print('${first(7)}');
  final String? present = 'local';
  print(present!);
  final Book? missing = null;
  print('before');
  print(titleOf(missing));
  print('after');
}
",
        "Dune\nHerbert\ngeneric\n7\nlocal\nbefore\nUnhandled exception:\nNull check operator used on a null value\n",
    );
}

/// [FLAVOR-DART-THROW] An exception nothing catches ends the program with exit status 255, as `dart run` does, and
/// runs nothing after it (#864). `assert_run` holds every program that prints the report to that status.
#[test]
fn an_uncaught_exception_fails_the_program_and_a_caught_one_does_not() {
    let program = |body: &str| {
        format!("int half(int n) => n.isEven ? n ~/ 2 : throw Exception('odd');\n{body}\n")
    };
    for (name, body, expected) in [
        (
            "dart_uncaught_void",
            "void main() { print('one'); throw Exception('boom'); }",
            "one\nUnhandled exception:\nException: boom\n",
        ),
        (
            "dart_uncaught_in_call",
            "void main() { print(half(4)); print(half(3)); print('after'); }",
            "2\nUnhandled exception:\nException: odd\n",
        ),
        (
            "dart_uncaught_rethrow",
            "void main() { try { half(1); } catch (e) { print('seen'); rethrow; } }",
            "seen\nUnhandled exception:\nException: odd\n",
        ),
        (
            "dart_uncaught_int_main",
            "int main() { print('int'); half(5); return 0; }",
            "int\nUnhandled exception:\nException: odd\n",
        ),
        (
            "dart_caught",
            "void main() { try { half(1); } catch (e) { print('caught'); } print(half(6)); }",
            "caught\n3\n",
        ),
        ("dart_no_throw", "main() { print('done'); }", "done\n"),
    ] {
        assert_flavored_output(name, "dart", &program(body), expected);
    }
}

/// [FLAVOR-DART-ASSERT] Success continues. Failure evaluates the diagnostic once and exits the entry.
#[test]
fn dart_assertions_evaluate_each_condition_once_and_only_report_failure() {
    assert_flavored_output(
        "dart_assertion",
        "dart",
        r"
bool condition(bool valid) {
  print('condition=$valid');
  return valid;
}

String failureMessage() {
  print('computed diagnostic');
  return 'guard denied';
}

void checked(bool valid) {
  assert(condition(valid), failureMessage(),);
  print('accepted');
}

void main() {
  assert(true,);
  checked(true);
  checked(false);
  print('unreachable');
}
",
        "condition=true\naccepted\ncondition=false\ncomputed diagnostic\nUnhandled exception:\nFailed assertion: guard denied\n",
    );
}

/// [FLAVOR-DART-ENUM-SHORTHAND] [FLAVOR-DART-ENUM-FIELDS]
#[test]
fn dart_dot_enum_patterns_follow_the_typed_scrutinee() {
    assert_flavored_output(
        "dart_dot_enum_patterns",
        "dart",
        r"
enum Direction { forward, reverse, stopped }
enum Other { forward, reverse }
enum Decoration {
  branch('├─', 2),
  leaf('└─', 1),
  none('  ', 0);

  const Decoration(this.glyph, this.weight);

  final String glyph;
  final int weight;

  String twice() => glyph + glyph;
}

class Motor {
  final Direction _direction;
  Motor(this._direction);
  String describe() => switch (this._direction) {
    .forward || .reverse => 'moving',
    .stopped => 'still',
  };
}

String label(Other direction) => switch (direction) {
  .forward => 'other-forward',
  .reverse => 'other-reverse',
};

void main() {
  final motor = Motor(Direction.reverse);
  final stopped = Motor(Direction.stopped);
  final Direction selected = .forward;
  print(motor.describe());
  print(stopped.describe());
  print(label(Other.forward));
  print(switch (selected) {
    .forward => 'selected-forward',
    _ => 'selected-other',
  });
  final Decoration leaf = Decoration.leaf;
  print('[${Decoration.branch.glyph}] [${leaf.glyph}] ${leaf.twice()} ${Decoration.none.weight + leaf.weight}');
}
",
        "moving\nstill\nother-forward\nselected-forward\n[├─] [└─] └─└─ 1\n",
    );
}

/// [FLAVOR-DART-CASCADE-ASSIGN]
#[test]
fn dart_cascade_assignments_call_setters_and_keep_the_receiver() {
    assert_flavored_output(
        "dart_cascade_setter",
        "dart",
        r"
class Sink {
  final String name;
  Sink(this.name);
  set value(int input) { print('$name=$input'); }
  String get observed {
    print('read=$name');
    return name;
  }
  void done() { print('done=$name'); }
}

Sink receiver() {
  print('receiver');
  return Sink('original');
}

int amount(int input) {
  print('rhs=$input');
  return input;
}

void main() {
  final sink = receiver()
    ..value = true ? amount(2) : amount(99)
    ..value = amount(3)
    ..observed
    ..done();
  print(sink.name);
}
",
        "receiver\nrhs=2\noriginal=2\nrhs=3\noriginal=3\nread=original\ndone=original\noriginal\n",
    );
}

/// [FLAVOR-DART-CONSTRUCTOR-TEAR-OFF]
#[test]
fn dart_unnamed_constructor_tear_off_creates_values_only_on_invocation() {
    assert_flavored_output(
        "dart_constructor_tear_off",
        "dart",
        r"
class Meter {
  final int value;
  Meter(this.value);
}

void report(Meter Function(int) create) {
  print('before');
  print(create(7).value);
  print(create(12).value);
}

void main() {
  final create = Meter.new;
  report(create);
  print(Meter.new(19).value);
}
",
        "before\n7\n12\n19\n",
    );
}

/// [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]
#[test]
fn dart_constructor_initializers_run_in_order_through_direct_calls_and_tear_offs() {
    assert_flavored_output(
        "dart_constructor_initializers",
        "dart",
        r"
int observe(String name, int value) {
  print('$name=$value');
  return value;
}

class Range {
  final int low;
  final int high;
  Range(int start, int end)
      : high = observe('high', end),
        low = observe('low', start);
}

class Note {
  final String caption;
  final String? details;
  const Note([this.caption = 'empty']) : details = null;
}

String caption() {
  print('caption evaluated');
  return 'supplied';
}

void main() {
  final make = Range.new;
  print('bound');
  final first = make(3, 7);
  final second = Range(10, 12);
  print('${first.low}..${first.high}');
  print('${second.low}..${second.high}');
  const omitted = Note();
  final explicit = Note(caption());
  print('${omitted.caption} ${omitted.details == null}');
  print('${explicit.caption} ${explicit.details == null}');
}
",
        "bound\nhigh=7\nlow=3\nhigh=12\nlow=10\n3..7\n10..12\ncaption evaluated\nempty true\nsupplied true\n",
    );
}

/// [FLAVOR-DART-SHIFTS]
#[test]
fn dart_integer_shifts_preserve_precedence_and_check_counts() {
    assert_flavored_output(
        "dart_shifts",
        "dart",
        r"
int observe(String label, int value) {
  print(label);
  return value;
}
void main() {
  print('${1 << 2 + 1} ${16 >> 2 >> 1} ${16 >> 2 & 1}');
  print('${-16 >> 2} ${-16 >>> 2} ${-16 >> 64} ${-16 >>> 64} ${1 << 64}');
  print(observe('left', 16) >> observe('count', 2));
  print(1 << observe('negative count', -1));
  print('unreachable');
}",
        "8 2 0\n-4 4611686018427387900 -1 0 0\nleft\ncount\n4\nnegative count\nUnhandled exception:\nNegative shift count\n",
    );
}
