//! What a constructor's initializer list sets reaches the object, whatever
//! the class (#858) ([FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]).
use super::assert_flavored_output;

/// A sealed or abstract class's subclass keeps literals, sums of its formals
/// and values made from plain, optional and named parameters.
#[test]
fn a_subclass_keeps_what_its_initializer_list_sets() {
    assert_flavored_output(
        "dart_subclass_initializers",
        "dart",
        SUBCLASSES,
        "3.0 9.0\nn:abcd 6 true\nn:ab 7 false\n2 none\n2 x\nboxed\ngreen\nwoof\n2\n",
    );
}

/// The unnamed and the named constructor of one sealed subclass each set
/// their own literal.
#[test]
fn a_sealed_subclass_sets_the_same_field_from_both_constructors() {
    assert_flavored_output("dart_sealed_card", "dart", CARD, "[elevated]\n[filled]\n");
}

/// A generic class computes a field from its formals, and an argument with an
/// effect runs once though two fields and the initializer read it.
#[test]
fn a_generic_class_computes_a_field_from_arguments_that_run_once() {
    assert_flavored_output(
        "dart_generic_initializers",
        "dart",
        GENERIC,
        "8 w4 a\n10\n1 2 w1 1\n",
    );
}

const SUBCLASSES: &str = r"
sealed class Shape {
  const Shape();
}

class Square extends Shape {
  final double side;
  final double area;
  const Square(this.side) : area = side * side;
}

class Named extends Shape {
  final String label;
  final int size;
  final bool big;
  Named({required String name, int extra = 2}) : label = 'n:$name', size = name.length + extra, big = name.length > 3;
}

class Mixed extends Shape {
  final List<int> items;
  final String? note;
  const Mixed(int first, {this.note}) : items = const [1, 2];
}

String tell(Shape s) => switch (s) {
  Square(side: final a, area: final b) => '$a $b',
  Named(label: final l, size: final n, big: final g) => '$l $n $g',
  Mixed(items: final i, note: final t) => '${i.length} ${t ?? 'none'}',
};

class Box<T> {
  final T value;
  final String tag;
  const Box(this.value) : tag = 'boxed';
}

abstract class Animal {
  const Animal();
  String speak();
}

class Dog extends Animal {
  final String sound;
  const Dog() : sound = 'woof';
  @override
  String speak() => sound;
}

abstract class Plain {
  const Plain();
}

class Leaf extends Plain {
  final int weight;
  final String colour;
  const Leaf(this.weight) : colour = 'green';
}

void main() {
  print(tell(Square(3.0)));
  print(tell(Named(name: 'abcd')));
  print(tell(Named(name: 'ab', extra: 5)));
  print(tell(const Mixed(1)));
  print(tell(const Mixed(1, note: 'x')));
  print(const Box(3).tag);
  const leaf = Leaf(2);
  print(leaf.colour);
  print(const Dog().speak());
  print('${const Leaf(2).weight}');
}
";

const CARD: &str = r"
sealed class Widget {
  const Widget();
}

class Text extends Widget {
  final String data;
  const Text(this.data);
}

class Card extends Widget {
  final String variant;
  final Widget? child;
  const Card({this.child}) : variant = 'elevated';
  const Card.filled({this.child}) : variant = 'filled';
}

String variantOf(Widget widget) => switch (widget) {
  Card(variant: final v, child: _) => v,
  _ => 'not a card',
};

void main() {
  print('[${variantOf(const Card(child: Text('a')))}]');
  print('[${variantOf(const Card.filled(child: Text('a')))}]');
}
";

const GENERIC: &str = r"
class Sized<T> {
  final T value;
  final int width;
  final int twice;
  final String tag;
  const Sized(this.value, this.width) : twice = width * 2, tag = 'w$width';
}
int calls = 0;
int next() { calls = calls + 1; return calls; }
void main() {
  final width = 4;
  final s = Sized('a', width);
  print('${s.twice} ${s.tag} ${s.value}');
  print('${Sized(1.5, width + 1).twice}');
  final once = Sized(true, next());
  print('${once.width} ${once.twice} ${once.tag} $calls');
}
";
