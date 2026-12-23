//! What a constructor's initializer list sets reaches the object, whatever
//! the class (#858) ([FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]).
use super::assert_flavored_output;
use std::process::Command;

/// What `--check` says of `source`, which it must refuse.
fn refused_errors(name: &str, source: &str) -> std::io::Result<String> {
    let path = std::env::temp_dir().join(format!("{name}_{}.dart", std::process::id()));
    std::fs::write(&path, source)?;
    let checked = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&path)
        .arg("--check")
        .output();
    std::fs::remove_file(&path)?;
    let checked = checked?;
    let errors = String::from_utf8_lossy(&checked.stderr).into_owned();
    assert!(!checked.status.success(), "accepted {name}: {errors}");
    Ok(errors)
}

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

/// An initializer reads the constructor's argument, never the field of the same
/// name it or another one sets, nor a caller's local; an argument runs once.
#[test]
fn a_parameter_that_shares_a_field_s_name_is_not_the_field() {
    assert_flavored_output(
        "dart_shared_names",
        "dart",
        SHARED_NAMES,
        "4 7 99\n30\nabc 3\n15\n8\n1.5 6.0\n",
    );
    let (source, expected) = shared_name_matrix();
    assert_flavored_output("dart_shared_name_matrix", "dart", &source, &expected);
}

/// What an initializer list makes of the argument `w`: the fields `w` and `d`.
type Computed = fn(i64) -> (i64, i64);

const LISTS: [(&str, &str, Computed); 5] = [
    ("Both", "w = w + 1, d = w * 2", |w| (w + 1, w * 2)),
    ("Rev", "d = w * 2, w = w + 1", |w| (w + 1, w * 2)),
    ("Swap", "w = 3, d = w", |w| (3, w)),
    ("Same", "w = w, d = w + w", |w| (w, w + w)),
    ("Drop", "w = 9, d = 7", |_| (9, 7)),
];

/// What a call passes for `w`, and whether that runs `next()`; else it is 4.
type Use = (&'static str, bool);

/// A parameter list and its calls.
const PARAMS: [(&str, &str, &[Use]); 4] = [
    ("Pos", "int w", &[("next()", true)]),
    ("Opt", "[int w = 4]", &[("next()", true), ("", false)]),
    ("Named", "{int w = 4}", &[("w: next()", true), ("", false)]),
    ("Req", "{required int w}", &[("w: next()", true)]),
];

/// The class's name, what it extends, and whether it is generic.
const KINDS: [(&str, &str, bool); 5] = [
    ("Plain", "", false),
    ("Generic", "", true),
    ("Sealed", " extends S", false),
    ("SealedGeneric", " extends G<T>", true),
    ("Abstract", " extends A", false),
];

/// The class `name` with `params` and the list `set`, and a function `show`ing
/// both fields: a sealed one is read by its pattern.
fn declared(
    name: &str,
    (kind, parent, generic): (&str, &str, bool),
    params: &str,
    set: &str,
) -> String {
    let (tparam, field, formal, targ) = if generic {
        ("<T>", "final T v; ", "this.v, ", "<String>")
    } else {
        ("", "", "", "")
    };
    let (taken, body) = if kind.starts_with("Sealed") {
        let base = parent.trim_start_matches(" extends ").replace("<T>", targ);
        let arm = format!("case {name}(w: final w, d: final d): print('{name} $w $d');");
        (
            base,
            format!("switch (o) {{ {arm} default: print('other'); }}"),
        )
    } else {
        let shown = format!("print('{name} ${{o.w}} ${{o.d}}');");
        (format!("{name}{targ}"), shown)
    };
    format!(
        "class {name}{tparam}{parent} {{ {field}final int w; final int d; \
         {name}({formal}{params}) : {set}; }}\nvoid show{name}({taken} o) {{ {body} }}\n"
    )
}

/// Every kind of class with every parameter list and initializer list above.
fn shared_name_matrix() -> (String, String) {
    let mut classes = vec![MATRIX_PRELUDE.to_owned()];
    let (mut calls, mut expected, mut seen) = (Vec::new(), Vec::new(), 0);
    let shapes = PARAMS
        .iter()
        .flat_map(|params| LISTS.map(|list| (params, list)));
    for (kind, ((style, params, uses), (list, set, computed))) in KINDS
        .into_iter()
        .flat_map(|kind| shapes.clone().map(move |shape| (kind, shape)))
    {
        let name = format!("{}{style}{list}", kind.0);
        classes.push(declared(&name, kind, params, set));
        let given = if kind.2 { "<String>('p', " } else { "(" };
        for (argument, ran) in *uses {
            calls.push(format!("  show{name}({name}{given}{argument}));\n"));
            seen += i64::from(*ran);
            let (w, d) = computed(if *ran { seen } else { 4 });
            expected.push(format!("{name} {w} {d}\n"));
        }
    }
    let (classes, calls) = (classes.concat(), calls.concat());
    let source = format!("{classes}void main() {{\n{calls}  print('$seen');\n}}\n");
    (source, format!("{}{seen}\n", expected.concat()))
}

const MATRIX_PRELUDE: &str = "int seen = 0;\nint next() { seen += 1; return seen; }\n\
    sealed class S {}\nsealed class G<T> {}\nabstract class A { const A(); }\n";

/// A body the frontend cannot run is refused where the object is made, never
/// skipped (#875); an empty one asks for nothing.
#[test]
fn a_constructor_body_that_cannot_run_is_refused() -> std::io::Result<()> {
    let refused = [
        (
            "generic",
            "class B<T> { final T v; B(this.v) { print('x'); } }",
            "B<int>(1)",
        ),
        (
            "plain",
            "class B { final int w; B(int w) : w = w + 1 { print('x'); } }",
            "B(1)",
        ),
        (
            "both",
            "class B<T> { final T v; final int w; B(this.v, int w) : w = w { print(w); } }",
            "B<int>(1, 2)",
        ),
        (
            "mutable",
            "class B { int w; B(int q) : w = q { print('x'); } }",
            "B(1)",
        ),
    ];
    for (name, class, made) in refused {
        let source = format!("{class}\nvoid main() {{ final b = {made}; print('made'); }}\n");
        let errors = refused_errors(&format!("dart_dropped_body_{name}"), &source)?;
        assert!(errors.contains(".dart:2:25:"), "{name}: {errors}");
        assert!(
            errors.contains("a constructor body in a generic class"),
            "{name}: {errors}"
        );
    }
    assert_flavored_output(
        "dart_bodies_that_run",
        "dart",
        "class E<T> { final T v; E(this.v) {} }\n\
         class F { final int w; F(this.w) { print('ran'); } }\n\
         void main() { print(E<int>(3).v); print(F(4).w); }\n",
        "3\nran\n4\n",
    );
    Ok(())
}

const SHARED_NAMES: &str = r"class S<T> { final T v; final int a; final int b; S(this.v, int a, int b) : a = b - 1, b = a - 1; }
class K<T> { static const int k = 10; final T v; final int w; K(this.v, int x) : w = x * k; }
class N<T> { final T v; final String? s; final int n; N(this.v, String s) : s = s, n = s.length; }
class F<T> { final T v; final int Function(int) f; final int r; F(this.v, int Function(int) g) : f = g, r = g(3); }
class P<T> { final T v; final int _x; P(this.v, {required int x}) : _x = x; int get x => _x; }
class D<T> { final T v; final double w; final double d; D(this.v, double w) : w = w / 2, d = w * 2; }
void main() {
  const k = 99;
  final a = 5; final b = 8;
  final s = S<String>('p', b, a);
  print('${s.a} ${s.b} $k');
  print(K<int>(1, 3).w);
  final n = N<int>(1, 'abc');
  print('${n.s} ${n.n}');
  final f = F<int>(1, (int q) => q * a);
  print('${f.r}');
  print(P<int>(1, x: b).x);
  final d = D<int>(1, 3);
  print('${d.w} ${d.d}');
}
";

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
