//! A call through a function stored in a field ([FLAVOR-DART-FIELD-CALL]):
//! `o.onSet(v)` reads the field and calls what it holds, also where the class
//! is mutable and its fields are read through accessors.
use super::assert_flavored_output;

/// A `void` and a value-returning callback of a mutable class, called from
/// outside, through a function's parameter, read into a local first and from
/// the class's own method; then the same call on a `const` class and on a
/// generic one.
#[test]
fn a_function_held_in_a_field_is_called_through_the_field() {
    assert_flavored_output(
        "dart_field_calls",
        "dart",
        SOURCE,
        "7\n8\n15\n10\n12 6\n24\n18\n42\n3\n",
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
}

class Fixed {
  final int Function(int) add;
  const Fixed(this.add);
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
}
";
