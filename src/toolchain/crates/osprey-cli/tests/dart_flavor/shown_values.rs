//! Lazy iterables, and values whose type only the run knows, shown as Dart's
//! `toString` does ([FLAVOR-DART-SHOW]). `m.keys` printed `[a]` for `(a)`. The
//! expected output is Dart SDK 3.14.3's (`dart run`).
use super::effect_execution::{assert_flavored_output, execute};
use super::refused_errors;

const LAZY: &str = r"
void main() {
  final m = {'a': 1};
  print('${m.keys} ${m.values} ${m.entries}');
  print([1, 2].map((i) => i * 2));
  print([1, 2, 3].where((i) => i > 1));
  print([3, 1].reversed);
  print('${[3, 1].take(1)} ${[3, 1].skip(1)}');
  print({1, 2}.map((e) => '$e'));
  print(<int>[].map((e) => e));
  print([1, 2].expand((e) => [e, e]));
  print([m.keys, m.keys]);
  final keys = m.keys;
  print('keys: $keys, ${keys.length} ${keys.toString()}');
  final short = 1 > 2;
  print(short ? m.keys : m.keys.map((k) => 'x$k'));
  Map<String, int>? maybe = {'b': 2};
  print(maybe?.keys);
  print([1, 2].map((i) => i + 1).toList());
  print([1, 2, 3].reversed.toList());
  print(m.keys.toSet());
  print(List.generate(22, (i) => i).where((i) => true));
}
";

const LAZY_PRINTS: &str = "\
(a) (1) (MapEntry(a: 1))
(2, 4)
(2, 3)
(1, 3)
(3) (1)
(1, 2)
()
(1, 1, 2, 2)
[(a), (a)]
keys: (a), 1 (a)
(xa)
(b)
[2, 3]
[3, 2, 1]
{a}
(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21)
";

const HELD: &str = r"
enum Hue { red, blue }
class Tag {
  final int k;
  Tag(this.k);
  @override
  String toString() => 'Tag$k';
}
void show(Object? held) {
  print(held);
  print('<$held>');
}
void showed<T>(T held) => print('<$held>');
T same<T>(T held) => held;
List<T> two<T>(T held) => [held, held];
void main() {
  Object held = 1;
  print(held);
  held = 'x';
  print(held);
  held = 2.0;
  print(held);
  held = true;
  print('$held ${held.toString()}');
  held = Hue.red;
  print('$held ${held.toString()}');
  held = [1, 2];
  print(held);
  Object? none;
  print('$none');
  show('s');
  show(1.5);
  show(3.0);
  show(null);
  show(Hue.blue);
  show([1, 2]);
  showed('a');
  showed(3);
  showed(Hue.red);
  print('${same(Tag(1))} ${same(Hue.red)} ${two(Tag(2))} ${two(2.0)}');
  print(<Object>[Hue.red, Hue.blue]);
  print(<Object>[1, 2]);
  try {
    throw Hue.red;
  } catch (e) {
    print(e);
  }
  try {
    throw 'text';
  } catch (e) {
    print('$e');
  }
}
";

const HELD_PRINTS: &str = "\
1
x
2.0
true true
Hue.red Hue.red
[1, 2]
null
s
<s>
1.5
<1.5>
3.0
<3.0>
null
<null>
Hue.blue
<Hue.blue>
[1, 2]
<[1, 2]>
<a>
<3>
<Hue.red>
Tag1 Hue.red [Tag2, Tag2] [2.0, 2.0]
[Hue.red, Hue.blue]
[1, 2]
Hue.red
text
";

/// A program's name, its text, and what the compiler says of it.
type Refusal = (&'static str, &'static str, &'static str);

const REFUSED: [Refusal; 7] = [
    (
        "declared",
        r"void main() { Iterable<int> v = [1, 2]; print(v); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
    (
        "chosen",
        r"void main() { final m = {'a': 1}; print(1 > 2 ? m.keys : ['z']); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
    (
        "fallback",
        r"void main() { final m = {'a': 1}; Iterable<String>? none; print(none ?? m.keys); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
    (
        "assigned",
        r"void main() { final m = {'a': 1}; var ks = m.keys.where((k) => true); ks = ['q']; print(ks); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
    (
        "among",
        r"void main() { final m = {'a': 1}; print([m.keys, ['q']]); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
    (
        "switched",
        r"void main() { print(switch (1) { 1 => [1].map((i) => 'a'), _ => ['b'] }); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
    (
        "parameter",
        r"void show(Iterable<int> v) { print('$v'); } void main() { show([1]); }",
        "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first",
    ),
];

/// Programs that run up to a text nothing in them knows.
const STOPPED: [Refusal; 11] = [
    (
        "thrown",
        r"class Failure { final int k; Failure(this.k); @override String toString() => 'F$k'; } void raise(Object e) { throw e; } void main() { try { raise(Failure(1)); } catch (e) { print('$e'); } }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "thrown_past",
        r"class Failure { final int k; Failure(this.k); } void raise(Object e) { throw e; } void main() { raise(Failure(1)); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "held",
        r"class Tag { final int k; Tag(this.k); @override String toString() => 'Tag$k'; } class Box<T> { final T held; Box(this.held); @override String toString() => 'Box($held)'; } void main() { Object held = Tag(1); print(held); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "to_string",
        r"class Tag { final int k; Tag(this.k); @override String toString() => 'Tag$k'; } class Box<T> { final T held; Box(this.held); @override String toString() => 'Box($held)'; } void main() { dynamic held = Tag(1); print(held.toString()); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "list",
        r"class Tag { final int k; Tag(this.k); @override String toString() => 'Tag$k'; } class Box<T> { final T held; Box(this.held); @override String toString() => 'Box($held)'; } void main() { final tags = <Object>[Tag(1)]; print(tags); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "map",
        r"void main() { Object held = {'a': 1}; print('$held'); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "passed",
        r"class Tag { final int k; Tag(this.k); @override String toString() => 'Tag$k'; } class Box<T> { final T held; Box(this.held); @override String toString() => 'Box($held)'; } void show<T>(T held) => print('<$held>'); void main() { show(Tag(1)); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "bare",
        r"class A { @override String toString() => 'a'; } String s<T>(T a) => '$a'; void main() { print(s(A())); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "boxed",
        r"class Tag { final int k; Tag(this.k); @override String toString() => 'Tag$k'; } class Box<T> { final T held; Box(this.held); @override String toString() => 'Box($held)'; } void main() { print(Box(Tag(1))); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "untyped",
        r"class Tag { final int k; Tag(this.k); @override String toString() => 'Tag$k'; } class Box<T> { final T held; Box(this.held); @override String toString() => 'Box($held)'; } make(int k) => Tag(k); void main() { print(make(1)); }",
        "the text of an object or a collection, where the program does not say its type",
    ),
    (
        "long",
        r"void main() { print([1000000001, 1000000002, 1000000003, 1000000004, 1000000005, 1000000006, 1000000007].where((i) => i > 1)); }",
        "the text of an iterable of 80 characters or more, which Dart shortens",
    ),
];

/// An iterable that a list, a set or a map gives is shown in parentheses.
#[test]
fn a_lazy_iterable_is_not_shown_as_a_list() {
    assert_flavored_output("dart_shown_lazy", "dart", LAZY, LAZY_PRINTS);
}

/// A held number, text, boolean, enum case or list of numbers says what it is.
#[test]
fn a_held_value_shows_what_it_is() {
    assert_flavored_output("dart_shown_held", "dart", HELD, HELD_PRINTS);
}

/// A written `Iterable` may be a list, which Dart shows with other brackets.
#[test]
fn an_iterable_that_may_be_a_list_is_refused() -> std::io::Result<()> {
    for (name, source, wanted) in REFUSED {
        let said = refused_errors(&format!("dart_shown_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    Ok(())
}

/// The text of a held object needs its class, which the program does not say.
/// It stops there; it printed `{ k: 1 }`.
#[test]
fn a_text_that_nothing_knows_stops_the_program() -> std::io::Result<()> {
    for (name, source, wanted) in STOPPED {
        for memory in ["gc", "arc"] {
            let run = execute(&format!("dart_shown_{name}"), "dart", source, memory)?;
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(!run.status.success(), "{name} {memory}: {said}");
            assert_eq!(
                said,
                format!("Unhandled exception:\nUnimplementedError: {wanted}\n")
            );
        }
    }
    Ok(())
}
