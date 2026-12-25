//! A call through a function stored in a field ([FLAVOR-DART-FIELD-CALL]):
//! `o.onSet(v)` reads the field and calls what it holds, also where the class
//! is mutable and its fields are read through accessors.
use super::assert_flavored_output;

/// A `void` and a value-returning callback of a mutable class, called from
/// outside, through a function's parameter, read into a local first and from
/// the class's own methods, bare and through `this`; then the same call on a `const` class and on a
/// generic one.
#[test]
fn a_function_held_in_a_field_is_called_through_the_field() {
    assert_flavored_output(
        "dart_field_calls",
        "dart",
        SOURCE,
        "7\n8\n15\n10\n12 6\n24\n18\n42\n3\n16 4\n32\n3\n",
    );
}

const SOURCE: &str = r"class Box {
  int held = 0;
  final void Function(int) onSet;
  final int Function(int) twice;
  final int Function(int, int) scaled;
  Box(this.onSet, this.twice, this.scaled);

  void fire(int v) {
    onSet(v);
    held = twice(v);
  }

  void refire(int v) {
    this.onSet(v);
    this.held = this.twice(v) + this.scaled(v, 2);
  }

  int doubled() => this.held * 2;
}

class Fixed {
  final int Function(int) add;
  const Fixed(this.add);
}

class Stepper {
  final int Function(int) step;
  const Stepper(this.step);

  int both(int v) => this.step(this.step(v));
}

class Pair<T> {
  final T last;
  final T Function(T) step;
  const Pair(this.last, this.step);
}

int through(Box box, int v) => box.twice(v);

int _inc(int v) => v + 1;

void main() {
  var seen = 0;
  final box = Box(
    (int v) {
      seen = v;
    },
    (int v) => v * 2,
    (int v, int times) => v * times,
  );
  box.onSet(7);
  print(seen);
  print(box.twice(4));
  print(box.scaled(3, 5));
  final f = box.twice;
  print(f(5));
  box.fire(6);
  print('${box.held} $seen');
  box.held = box.twice(box.held);
  print(box.held);
  print(through(box, 9));
  print(const Fixed(_inc).add(41));
  final pair = Pair<int>(1, (int v) => v + 1);
  print(pair.step(pair.step(pair.last)));
  box.refire(4);
  print('${box.held} $seen');
  print(box.doubled());
  print(const Stepper(_inc).both(1));
}
";

/// A subclass with no field of its own, of a mutable class whose fields start
/// from their initializers ([FLAVOR-DART-INHERIT-CONCRETE]): the inherited
/// function field is called bare, through `this` and from outside, and the
/// inherited field is written from the base's method, the subclass's and from
/// outside.
#[test]
fn a_subclass_calls_the_function_field_it_inherits_from_a_mutable_class() {
    assert_flavored_output(
        "dart_inherited_field_calls",
        "dart",
        INHERITED,
        "6\n8\n10\n1\n",
    );
}

const INHERITED: &str = r"int _dbl(int v) => v * 2;

class Base {
  int held = 0;
  final int Function(int) twice = _dbl;

  void fire(int v) {
    held = twice(v);
  }
}

class Sub extends Base {
  void again(int v) {
    held = twice(v) + this.twice(v);
  }
}

void main() {
  final sub = Sub();
  sub.fire(3);
  print(sub.held);
  sub.again(2);
  print(sub.held);
  print(sub.twice(5));
  sub.held = 1;
  print(sub.held);
}
";
