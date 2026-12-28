//! #755: `this as Base<X>` across subclass layouts, and a vtable family's
//! generic methods, held one slot per type-argument tuple their calls fix
//! ([FLAVOR-DART-GENERIC-VTABLE-METHODS]).
use super::{assert_flavored_output, effect_execution};

const SEVERAL_TYPES: &str = r"
abstract class Source<T> {
  const Source();
  T get value;
  U pick<U>(U first, U second) => first;
}

class Fixed extends Source<double> {
  const Fixed(this.v);
  final double v;
  double get value => v;
}

class Named extends Source<String> {
  const Named(this.v);
  final String v;
  String get value => v;
  @override
  U pick<U>(U first, U second) => second;
}

void main() {
  final Source<double> fixed = Fixed(4.0);
  final Source<String> named = Named('g');
  for (final n in [1, 2]) {
    print('${fixed.pick('x', 'y')} ${fixed.pick(1.5, 2.5)} ${fixed.pick(n, 7)}');
    print('${fixed.pick(true, false)} ${fixed.pick([n], [7])}');
  }
  print('${named.pick('x', 'y')} ${named.pick(1.5, 2.5)} ${named.pick(1, 2)}');
  print('${named.pick(true, false)} ${named.pick([1], [2])}');
}
";

const SEVERAL_TYPES_PRINTS: &str = "\
x 1.5 1
true [1]
x 1.5 2
true [2]
y 2.5 2
false [2]
";

/// #755, the issue's program: a vtable family's generic method (`drive<U>`)
/// casts `this` to one instantiation of its generic base and hands it to a
/// sibling family. The family record cannot hold a polymorphic closure, so
/// the method gets one slot per type-argument tuple its call sites fix.
#[test]
fn dart_generic_vtable_method_casts_this_to_an_instantiation() {
    assert_flavored_output(
        "dart_generic_vtable_this_cast",
        "dart",
        r"
abstract class Animatable<T> {
  T transform(double t);
  T at(Animation<double> parent) => transform(parent.value);
}

class Doubler extends Animatable<double> {
  @override
  double transform(double t) => t * 2;
}

abstract class Animation<T> {
  const Animation();
  T get value;
  U drive<U>(Animatable<U> child) {
    assert(this is Animation<double>);
    return child.at(this as Animation<double>);
  }
}

class Fixed extends Animation<double> {
  const Fixed(this.v);
  final double v;
  @override
  double get value => v;
}

class Named extends Animation<String> {
  Named(this.name, this.size);
  final String name;
  final int size;
  @override
  String get value => name;
}

void main() {
  print(Fixed(21.0).drive(Doubler()));
  print(Named('a', 1).value);
}",
        "42.0\na\n",
    );
}

/// #755: a generic family method called through a receiver typed as the
/// abstract base, with an inferred and an explicit type argument, and its
/// result used at that type.
#[test]
fn dart_generic_vtable_method_calls_fix_their_type_arguments() {
    assert_flavored_output(
        "dart_generic_vtable_call_sites",
        "dart",
        r"
abstract class Animatable<T> {
  T transform(double t);
  T at(Animation<double> parent) => transform(parent.value);
}

class Doubler extends Animatable<double> {
  @override
  double transform(double t) => t * 2;
}

abstract class Animation<T> {
  const Animation();
  T get value;
  U drive<U>(Animatable<U> child) => child.at(this as Animation<double>);
  U pick<U>(U first, U second) => first;
}

class Fixed extends Animation<double> {
  const Fixed(this.v);
  final double v;
  @override
  double get value => v;
}

void main() {
  final Animation<double> fixed = Fixed(4.0);
  print(fixed.drive(Doubler()) + 1.0);
  print(fixed.drive<double>(Doubler()));
  print('${fixed.pick('x', 'y')} ${fixed.pick(1, 2) + 10}');
}",
        "9.0\n8.0\nx 11\n",
    );
}

/// #755: `this as Base<X>` in a base method with two and three subclasses of
/// different field layouts, read through a method call and a getter, and
/// `this is Base<double>` on its true and false branches.
#[test]
fn dart_this_casts_and_tests_across_subclass_layouts() {
    assert_flavored_output(
        "dart_this_cast_subclass_layouts",
        "dart",
        r"
abstract class Animatable<T> {
  T transform(double t);
  T at(Animation<double> parent) => transform(parent.value);
}

class Doubler extends Animatable<double> {
  @override
  double transform(double t) => t * 2;
}

abstract class Animation<T> {
  const Animation();
  T get value;
  double viaCall(Animatable<double> child) => child.at(this as Animation<double>);
  double viaGetter() => (this as Animation<double>).value * 10;
  String kind() => this is Animation<double> ? 'double' : 'other';
}

class Fixed extends Animation<double> {
  const Fixed(this.v);
  final double v;
  @override
  double get value => v;
}

class Named extends Animation<String> {
  Named(this.name, this.size);
  final String name;
  final int size;
  @override
  String get value => name;
}

class Pulsing extends Animation<int> {
  Pulsing(this.count, this.labels, this.on);
  final int count;
  final List<String> labels;
  final bool on;
  @override
  int get value => count;
}

void main() {
  final Animation<double> fixed = Fixed(2.5);
  print(fixed.viaCall(Doubler()));
  print(fixed.viaGetter());
  print('${fixed.kind()} ${Named('a', 1).kind()} ${Pulsing(3, ['x'], true).kind()}');
  try {
    print(Named('b', 2).viaGetter());
  } catch (e) {
    print('caught');
  }
  print(Pulsing(4, ['y', 'z'], false).value);
}",
        "5.0\n25.0\ndouble other other\ncaught\n4\n",
    );
}

/// #755: a generic subclass of the base (`Box<T>` extends `Animation<double>`)
/// casts `this` to the instantiation it declares: only the base view must be
/// closed, and a self-call's explicit type argument follows the class's own
/// type parameters.
#[test]
fn dart_generic_subclass_casts_this_to_its_closed_base_instantiation() {
    assert_flavored_output(
        "dart_generic_subclass_this_cast",
        "dart",
        r"
abstract class Animatable<T> {
  T transform(double t);
  T at(Animation<double> parent) => transform(parent.value);
}

class Doubler extends Animatable<double> {
  @override
  double transform(double t) => t * 2;
}

abstract class Animation<T> {
  const Animation();
  T get value;
  U drive<U>(Animatable<U> child) => child.at(this as Animation<double>);
  double twice(Animatable<double> child) => this.drive<double>(child) + this.drive(child);
  bool isDouble() => this is Animation<double>;
}

class Box<T> extends Animation<double> {
  Box(this.v);
  final T v;
  @override
  double get value => 1.0;
}

void main() {
  final Animation<double> boxed = Box<String>('q');
  print(boxed.drive(Doubler()));
  print(Box(1.0).twice(Doubler()));
  print('${Box<int>(7).isDouble()} ${Box<int>(7).value}');
}",
        "2.0\n4.0\ntrue 1.0\n",
    );
}

/// #755: a family's generic method is held per instantiation, so a call
/// whose type arguments only a lambda's body would fix, or one at a type
/// parameter of the enclosing declaration, is rejected with a reason.
#[test]
fn dart_generic_vtable_method_type_arguments_it_cannot_hold_are_rejected() {
    let classes = r"
abstract class Animatable<T> {
  T transform(double t);
  T at(Animation<double> parent) => transform(parent.value);
}
abstract class Animation<T> {
  const Animation();
  T get value;
  U drive<U>(Animatable<U> child) => child.at(this as Animation<double>);
  U later<U>(U Function() make) => make();
}
class Fixed extends Animation<double> {
  const Fixed(this.v);
  final double v;
  double get value => v;
}
";
    let cases = [
        (
            format!("{classes}T run<T>(Animation<double> a, Animatable<T> child) => a.drive(child);\nvoid main() {{ print(run(Fixed(21.0), (null as dynamic))); }}\n"),
            "a generic method of an abstract class called at a type parameter of the enclosing declaration",
        ),
        (
            format!("{classes}void main() {{ print(Fixed(21.0).later(() => 42.0)); }}\n"),
            "a generic method of an abstract class called without the type arguments its arguments leave open",
        ),
    ];
    for (source, reason) in cases {
        let result =
            effect_execution::execute("dart_generic_vtable_unresolved", "dart", &source, "gc");
        assert!(result.is_ok(), "{result:?}");
        let Ok(output) = result else { return };
        assert!(!output.status.success(), "accepted {reason}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(reason), "{reason}\n{stderr}");
    }
}

/// One generic method called with five types in one program. The closures for
/// them were taken for one another, and the program did not compile.
#[test]
fn one_generic_method_serves_several_types() {
    assert_flavored_output(
        "dart_generic_vtable_types",
        "dart",
        SEVERAL_TYPES,
        SEVERAL_TYPES_PRINTS,
    );
}
