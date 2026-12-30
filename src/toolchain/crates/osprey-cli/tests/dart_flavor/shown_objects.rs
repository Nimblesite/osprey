//! Objects, enum cases and families of classes shown as Dart's `toString` does
//! ([FLAVOR-DART-SHOW]). They printed as `{ k: 1 }` and `Hue_red`. The expected
//! output is Dart SDK 3.14.3's (`dart run`).
use super::effect_execution::assert_flavored_output;

const CLASSES: &str = r"
class Tag {
  final int k;
  Tag(this.k);
  @override
  String toString() => 'Tag$k';
}
class Plain {
  final int k;
  Plain(this.k);
}
class Meter {
  int n = 0;
  void go() {
    n++;
  }
}
enum Hue { red, blue }
enum Mode {
  on('x', 1),
  off('y', 2);
  final String letter;
  final int n;
  const Mode(this.letter, this.n);
  String get upper => letter.toUpperCase();
}
class Box<T> {
  final T held;
  Box(this.held);
  @override
  String toString() => 'Box($held)';
}
class Pair<A, B> {
  final A a;
  final B b;
  const Pair(this.a, this.b);
}
Tag? find(int k) => k > 0 ? Tag(k) : null;
void main() {
  print(Tag(1));
  print('${Tag(2)} ${Plain(1)} ${Meter()} ${Hue.red}');
  print([Tag(1), Tag(2)]);
  print({'a': Plain(1)});
  print([
    [Hue.red, Hue.blue]
  ]);
  print({Hue.red: 1});
  print('${Mode.on} ${Mode.on.upper} ${Mode.off.n} ${[Mode.off]}');
  print('${find(1)} ${find(0)} ${find(0) ?? Tag(9)}');
  print('${Box(1)} ${Box('s')}');
  print('${Pair(1, 'a')} ${Pair(1, 'a').b}');
  print('${Tag(5).toString()} ${Plain(1).toString()} ${Hue.red.toString()}');
  print('${[Tag(6)].toString()} ${{'z': 1}.toString()} ${{'z'}.toString()}');
  print([Tag(1), Tag(2)].join('-'));
  print([Hue.red, Hue.blue].map((h) => '$h').toList());
  final text = StringBuffer()
    ..write(Tag(7))
    ..write(' ')
    ..write(Hue.red);
  print(text);
}
";

const CLASSES_PRINTS: &str = "\
Tag1
Tag2 Instance of 'Plain' Instance of 'Meter' Hue.red
[Tag1, Tag2]
{a: Instance of 'Plain'}
[[Hue.red, Hue.blue]]
{Hue.red: 1}
Mode.on X 2 [Mode.off]
Tag1 null Tag9
Box(1) Box(s)
Instance of 'Pair<int, String>' a
Tag5 Instance of 'Plain' Hue.red
[Tag6] {z: 1} {z}
Tag1-Tag2
[Hue.red, Hue.blue]
Tag7 Hue.red
";

const FAMILIES: &str = r"
abstract class Animal {
  String nm();
}
class Dog extends Animal {
  @override
  String nm() => 'dog';
}
class Cat extends Animal {
  @override
  String nm() => 'cat';
  @override
  String toString() => 'Cat!';
}
class Lion extends Cat {
  @override
  String toString() => 'Lion!';
}
abstract class Named {
  String get name;
  @override
  String toString() => 'Named:$name';
}
class Ann extends Named {
  @override
  String get name => 'ann';
}
class Bob extends Named {
  @override
  String get name => 'bob';
  @override
  String toString() => 'Bob!';
}
sealed class Event {}
class Up extends Event {
  final int by;
  Up(this.by);
}
class Down extends Event {
  final int to;
  Down(this.to);
}
class Pen {
  final Animal animal;
  Pen(this.animal);
  @override
  String toString() => 'Pen($animal, ${animal.toString()})';
}
Animal pick(int i) => i == 0 ? Dog() : Cat();
void show(Animal animal) => print('<$animal>');
void main() {
  Animal animal = Dog();
  print(animal);
  animal = Cat();
  print('$animal ${animal.toString()}');
  animal = Lion();
  print(animal);
  final animals = <Animal>[Dog(), Cat(), Lion()];
  print(animals);
  for (final each in animals) {
    show(each);
  }
  print('${pick(0)} ${pick(1)} ${Pen(Dog())} ${Pen(Cat())}');
  print({'a': pick(1)});
  final people = <Named>[Ann(), Bob()];
  print('$people ${Ann()} ${Bob()}');
  Event event = Up(2);
  print(event);
  event = Down(5);
  print([event, Up(1)]);
}
";

const FAMILIES_PRINTS: &str = "\
Instance of 'Dog'
Cat! Cat!
Lion!
[Instance of 'Dog', Cat!, Lion!]
<Instance of 'Dog'>
<Cat!>
<Lion!>
Instance of 'Dog' Cat! Pen(Instance of 'Dog', Instance of 'Dog') Pen(Cat!, Cat!)
{a: Cat!}
[Named:ann, Bob!] Named:ann Bob!
Instance of 'Up'
[Instance of 'Down', Instance of 'Up']
";

/// A class without a `toString` is `Instance of` it, alone and in a collection.
#[test]
fn a_class_shows_its_text_or_its_name() {
    assert_flavored_output("dart_shown_classes", "dart", CLASSES, CLASSES_PRINTS);
}

/// A value typed as an abstract or sealed class shows as the class it is.
#[test]
fn a_value_of_a_family_shows_as_its_own_class() {
    assert_flavored_output("dart_shown_families", "dart", FAMILIES, FAMILIES_PRINTS);
}
