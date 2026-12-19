use super::assert_flavored_output;

/// [FLAVOR-DART-CLASS-STATIC-SCOPE] [FLAVOR-DART-RECORDS]
#[test]
fn dart_class_static_fields_follow_lexical_scope() {
    assert_flavored_output(
        "dart_class_static_scope",
        "dart",
        r"
const int seed = 99;

class Counter {
  static const int seed = 7;
  static const List<int> values = [seed, 11];
  final int value;
  const Counter(this.value);

  int fromClass() => seed;
  int withArgument(int seed) => seed + value;
}

typedef Named = ({String path, bool caseSensitive});
typedef Mixed = (int, {String label});

Named named(String path) => (caseSensitive: path.length > 2, path: path);

void main() {
  final counter = Counter(3);
  print(seed);
  print(Counter.values);
  print(counter.fromClass());
  print(counter.withArgument(15));
  final Map<String, Named> paths = <String, Named>{};
  paths['home'] = named('/home');
  paths['root'] = (path: '/', caseSensitive: false);
  final Named home = paths['home']!;
  final Named root = paths['root']!;
  print('${home.path} ${home.caseSensitive} ${root.path} ${root.caseSensitive}');
  final Mixed mixed = (label: 'seven', 7);
  print(mixed.label);
}",
        "99\n[7, 11]\n7\n18\n/home true / false\nseven\n",
    );
}

/// [FLAVOR-DART-CONTEXTUAL-KEYWORDS]
#[test]
fn dart_sealed_is_accepted_in_declarations_and_expressions() {
    assert_flavored_output(
        "dart_contextual_sealed",
        "dart",
        r"
const int sealed = 11;

sealed class Choice {}
class First extends Choice {}

class Label {
  final int sealed;
  const Label(this.sealed);
}

void main() {
  final choice = First();
  final label = Label(17);
  print(sealed);
  print(label.sealed);
  print(switch (choice) { First() => 23 });
}",
        "11\n17\n23\n",
    );
}

/// [FLAVOR-DART-LOCAL-DECLARATORS]
/// Also [FLAVOR-DART-INSTANTIATION]: `same<int>` passed and bound as a value.
#[test]
fn dart_local_declarators_share_types_and_evaluate_in_order() {
    assert_flavored_output(
        "dart_local_declarators",
        "dart",
        r#"
int observe(String label, int value) {
  print(label);
  return value;
}
T same<T>(T value) => value;
int twice(int Function(int) step, int value) => step(step(value));
void main() {
  final echo = same<String>;
  print('${twice(same<int>, 4)} ${echo('kept')}');
  int first, second;
  first = 7;
  second = first;
  int a = observe('a', second), b = observe('b', a), c;
  c = b;
  final int d = observe('d', c), e = observe('e', d);
  var label = 'label', next = label;
  String? absent, present = next;
  print('$first $second $a $b $c $d $e ${absent ?? "empty"} ${present ?? "missing"}');
}"#,
        "4 kept\na\nb\nd\ne\n7 7 7 7 7 7 7 empty label\n",
    );
}

/// [FLAVOR-DART-INDEX-CASCADE]
#[test]
fn dart_indexed_cascades_keep_the_receiver_and_evaluate_indices_once() {
    assert_flavored_output(
        "dart_indexed_cascades",
        "dart",
        r"
List<List<int>> makeRows() {
  print('receiver');
  return [[7, 8], [9]];
}
List<List<int>> observeRows(List<List<int>> rows) =>
  rows..[index('expression row', 0)];
int index(String label, int value) {
  print(label);
  return value;
}
void main() {
  final List<List<int>> rows = makeRows()
    ..[index('row', 0)][index('column', 1)]
    ..[index('second row', 1)];
  final List<List<int>> fromExpression = observeRows(rows);
  print(fromExpression[0][0]);
  final missing = rows
    ..[index('bad row', 3)];
  print('unreachable');
}",
        "receiver\nrow\ncolumn\nsecond row\nexpression row\n7\nbad row\nUnhandled exception:\nList index out of range\n",
    );

    let result = super::effect_execution::execute(
        "dart_indexed_cascade_write",
        "dart",
        "void main() { final List<int> values = [7]..[0] = 9; print(values); }",
        "gc",
    );
    assert!(result.is_ok(), "{result:?}");
    let Ok(output) = result else { return };
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success() && stderr.contains("indexed cascade writes"),
        "{stderr}"
    );
}

/// [FLAVOR-DART-INDEX-OPERATORS]
#[test]
fn dart_declared_index_operators_dispatch_in_source_order() {
    assert_flavored_output(
        "dart_declared_index_operators",
        "dart",
        r"
class Port {
  final String name;
  Port(this.name);
  int operator [](int index) {
    print('$name read $index');
    return index;
  }
  void operator []=(int index, int value) {
    print('$name write $index=$value');
  }
}
class Mirror {
  final int value;
  Mirror(this.value);
  int operator [](int index) {
    print('mirror read $index');
    return value;
  }
}
int trace(String name, int value) {
  print(name);
  return value;
}
Port receiver(Port port) {
  print('receiver');
  return port;
}
void forward(Port port) {
  port[trace('statement index', 1)] = trace('statement value', 9);
  print(port[2]);
}
void main() {
  final Port port = Port('port');
  final Port alias = receiver(port)
    ..[trace('cascade index', 0)] = trace('cascade value', 7)
    ..[3];
  forward(alias);
  print(Port('temporary')[4]);
  final created = Port('inferred')..[5] = 11;
  print(created[6]);
  print(Mirror(12)[7]);
}",
        "receiver\ncascade index\ncascade value\nport write 0=7\nport read 3\nstatement index\nstatement value\nport write 1=9\nport read 2\n2\ntemporary read 4\n4\ninferred write 5=11\ninferred read 6\n6\nmirror read 7\n12\n",
    );
}

/// [FLAVOR-DART-RECORD-PATTERNS]
#[test]
fn dart_record_patterns_select_nullable_slots_and_scope_bindings() {
    assert_flavored_output(
        "dart_record_patterns",
        "dart",
        r"
class Ornament {
  final String? padding;
  Ornament(this.padding);
}
class Layout {
  final String? padding;
  final Ornament? decoration;
  Layout(this.padding, this.decoration);
  String describe() => switch ((padding, decoration?.padding)) {
    (null, final String? padding) => padding ?? 'empty',
    (final String? padding, null) => padding!,
    (_) => '${padding!}+${decoration!.padding!}',
  };
}
String? observe(String label, String? value) {
  print(label);
  return value;
}
String inspect(String? left, String? right) => switch (
  (observe('left', left) as String?, observe('right', right) as String?)
) {
  (null, final String? selected) when selected != null => selected!,
  (_) => 'fallback',
};
void main() {
  print(Layout(null, Ornament('paint')).describe());
  print(Layout('pad', null).describe());
  print(Layout('pad', Ornament('paint')).describe());
  print(Layout(null, null).describe());
  print(inspect(null, 'selected'));
}",
        "paint\npad\npad+paint\nempty\nleft\nright\nselected\n",
    );
}

/// [FLAVOR-DART-LIST-CONDITIONALS]
#[test]
fn dart_conditional_list_elements_evaluate_only_the_selected_branches() {
    assert_flavored_output(
        "dart_conditional_list_elements",
        "dart",
        r"
bool test(String label, bool state) {
  print(label);
  return state;
}
String item(String label) {
  print(label);
  return label;
}
List<String>? absent() {
  print('nullable spread');
  return null;
}
List<String> collect(bool many) => <String>[
  item('first'),
  if (test('outer', many)) ...<String>[item('alpha'), item('beta')]
  else if (test('inner', true)) item('other'),
  if (test('skip', false)) item('unreachable'),
  if (test('empty', true)) ...?absent(),
  item('last'),
];
void main() {
  for (final String value in collect(true)) print('out $value');
  for (final String value in collect(false)) print('out $value');
}",
        "first\nouter\nalpha\nbeta\nskip\nempty\nnullable spread\nlast\nout first\nout alpha\nout beta\nout last\nfirst\nouter\ninner\nother\nskip\nempty\nnullable spread\nlast\nout first\nout other\nout last\n",
    );
}

/// [FLAVOR-DART-LIST-FOR-IN]
#[test]
fn dart_list_iteration_preserves_order_and_lexical_scope() {
    assert_flavored_output(
        "dart_list_for_in",
        "dart",
        r"
List<String> seen(String trace, List<String> values) {
  print(trace);
  return values;
}
String label(String value) {
  print('label $value');
  return value;
}
List<String> options(bool multi) {
  final String value = 'outside';
  return <String>[
    for (final String value in seen('plain source', <String>['one', 'two'])) label(value),
    if (multi)
      for (var value in seen('outer source', <String>['three', 'skip', 'four']))
        if (value != 'skip')
          for (final suffix in seen('nested $value', <String>['a', 'b']))
            ...<String>[label('$value$suffix'), '$value$suffix end'],
    for (final String empty in seen('empty source', <String>[])) label(empty),
    label(value),
  ];
}
Map<String, String> table(bool multi, Map<String, String> extra, Map<String, String>? maybe) {
  return <String, String>{
    'base': 'zero',
    for (final String value in seen('map source', <String>['one', 'two'])) value: label(value),
    if (multi) 'multi': 'yes' else 'multi': 'no',
    ...extra,
    ...?maybe,
    for (int i = 0; i < 2; i++) 'i$i': '$i',
  };
}
Map<String, int> lengths(List<String> words) => {for (var word in words) word: word.length};
void main() {
  for (final String value in options(true)) print('out $value');
  for (final String value in options(false)) print('out $value');
  final t = table(true, <String, String>{'base': 'extra', 'x': 'y'}, null);
  print('${t.length} ${t['base']} ${t['one']} ${t['two']} ${t['multi']} ${t['x']} ${t['i0']} ${t['i1']}');
  final u = table(false, <String, String>{}, <String, String>{'m': 'maybe'});
  print('${u.length} ${u['base']} ${u['multi']} ${u['m']} ${u['one']} ${u['x']}');
  final w = lengths(<String>['ab', 'abc', 'ab']);
  print('${w.length} ${w['ab']} ${w['abc']}');
}",
        "plain source\nlabel one\nlabel two\nouter source\nnested three\nlabel threea\nlabel threeb\nnested four\nlabel foura\nlabel fourb\nempty source\nlabel outside\nout one\nout two\nout threea\nout threea end\nout threeb\nout threeb end\nout foura\nout foura end\nout fourb\nout fourb end\nout outside\nplain source\nlabel one\nlabel two\nempty source\nlabel outside\nout one\nout two\nout outside\nmap source\nlabel one\nlabel two\n7 extra one two yes y 0 1\nmap source\nlabel one\nlabel two\n7 zero no maybe one null\n2 2 3\n",
    );
}

/// [FLAVOR-DART-LIST-FOR-IN] C-style counting `for` in list literals.
#[test]
fn dart_c_style_collection_for_preserves_order_stride_and_scope() {
    assert_flavored_output(
        "dart_c_style_collection_for",
        "dart",
        r"
List<String> build(List<String> names) {
  final int i = 99;
  return <String>[
    for (int i = 0; i < names.length; i++) '${i}:${names[i]}',
    for (int i = 1; i <= 3; ++i)
      if (i != 2) 'inc=$i',
    for (int i = 0; i < 6; i += 2) 'step=$i',
    for (int i = 3; i > 0; i--) 'down=$i',
    for (int i = 2; i >= 0; i -= 1) ...<String>['ge=$i'],
    for (int i = 5; i < 3; i++) 'empty=$i',
    'outer=$i',
  ];
}
void main() {
  for (final String value in build(<String>['a', 'b'])) print(value);
}",
        "0:a\n1:b\ninc=1\ninc=3\nstep=0\nstep=2\nstep=4\ndown=3\ndown=2\ndown=1\nge=2\nge=1\nge=0\nouter=99\n",
    );
}

/// [FLAVOR-DART-LIST-FOR-IN]
#[test]
fn dart_list_c_style_for_elements_match_dart_order_and_capture() {
    assert_flavored_output(
        "list_c_for",
        "dart",
        r"
List<int> build(int n) {
  return <int>[
    for (int i = 0; i < n; i++) i * 10,
    for (var j = n; j > 0; j--)
      if (j != 2) j,
    for (int k = 0; k < 5; k += 2) ...<int>[k, k + 1],
  ];
}
List<int Function()> callbacks(int n) {
  return <int Function()>[
    for (int i = 0; i < n; i++) () => i + 100,
  ];
}
void main() {
  for (final v in build(3)) print('v $v');
  for (final fn in callbacks(3)) print('cb ${fn()}');
}",
        "v 0\nv 10\nv 20\nv 3\nv 1\nv 0\nv 1\nv 2\nv 3\nv 4\nv 5\ncb 100\ncb 101\ncb 102\n",
    );
}

/// [FLAVOR-DART-DIRECT-NAMED-CONSTRUCTORS]
#[test]
fn dart_named_generative_constructors_build_constant_fields() {
    assert_flavored_output(
        "dart_named_generative_constructors",
        "dart",
        r"
class Span {
  final double lower;
  final double upper;
  const Span(this.lower, this.upper);
}
class Breakpoint {
  final String name;
  final Span width;
  final bool enabled;
  const Breakpoint._({required this.name, required this.width, this.enabled = true});
  static const Breakpoint small = Breakpoint._(name: 'small', width: Span(600, 1023));
  static const Breakpoint large = Breakpoint._(width: Span(1440, 1919), name: 'large', enabled: false);
  static const Breakpoint open = Breakpoint._(name: 'open', width: Span(double.negativeInfinity, double.infinity));
}
String readName() {
  print('name');
  return 'custom';
}
Span readSpan() {
  print('span');
  return Span(2, 5);
}
void main() {
  print('${Breakpoint.small.name} ${Breakpoint.small.width.lower == 600.0} ${Breakpoint.small.enabled}');
  print('${Breakpoint.large.name} ${Breakpoint.large.width.upper == 1919.0} ${Breakpoint.large.enabled}');
  print('open ${Breakpoint.open.width.lower < -100.0} ${Breakpoint.open.width.upper > 100000.0}');
  final point = Breakpoint._(width: readSpan(), name: readName());
  print('${point.name} ${point.width.upper == 5.0} ${point.enabled}');
}",
        "small true true\nlarge true false\nopen true true\nspan\nname\ncustom true true\n",
    );
}

/// An abstract class nothing extends still type-checks and compiles: its own
/// abstract members dispatch through a vtable with no implementations
/// ([FLAVOR-DART-CLASSES]).
#[test]
fn abstract_class_without_subclasses_compiles() {
    assert_flavored_output(
        "dart_lone_abstract_class",
        "dart",
        r"
abstract class Prop<T> {
  const Prop();
  T get value => createDefaultValue();
  T createDefaultValue();
  void dispose() {}
}

abstract class Plain {
  const Plain();
  int get value => make();
  int make();
}

void main() {
  print('ok');
}
",
        "ok\n",
    );
}

/// Every generative constructor runs its body after its fields are set, on
/// plain and mutable classes, unnamed and named, with an initializer list
/// and with a body that only reads fields (#779) ([FLAVOR-DART-CONSTRUCTOR-BODY]).
#[test]
fn constructor_bodies_run_on_plain_and_mutable_classes() {
    assert_flavored_output(
        "dart_ctor_bodies_run",
        "dart",
        r"
class Log {
  String text = '';
  int entries = 0;
  void add(String s) { text = '$text$s;'; entries++; }
}

final Log log = Log();

class Box {
  int v;
  int seen = 0;
  Box(this.v) {
    log.add('box $v');
    seen = v * 2;
  }
  Box.named(this.v) {
    log.add('named $v');
  }
  void bump() { v++; }
}

class Plain {
  final int a;
  final int b;
  Plain(this.a, this.b) {
    log.add('plain ${a + b}');
  }
  Plain.two(this.a, this.b) {
    log.add('two ${a * b}');
  }
  Plain.silent(this.a, this.b);
}

class Sum {
  final int a;
  final int b;
  final int total;
  Sum(this.a, this.b) : total = a + b {
    log.add('sum $total');
  }
}

class Arrow {
  final int n;
  Arrow(this.n) => log.add('arrow $n');
}

class Twice {
  final int n;
  Twice(this.n) {
    if (n > 1) {
      log.add('big $n');
    } else {
      log.add('small $n');
    }
    for (var i = 0; i < n; i++) {
      log.add('i$i');
    }
  }
}

void main() {
  final b = Box(3);
  b.bump();
  final n = Box.named(9);
  print('${b.v} ${b.seen} ${n.v} ${n.seen}');
  final p = Plain(1, 2);
  final q = Plain.two(3, 4);
  final r = Plain.silent(5, 6);
  print('${p.a} ${q.b} ${r.a + r.b}');
  final s = Sum(10, 20);
  final a = Arrow(4);
  final t1 = Twice(1);
  final t2 = Twice(2);
  print('${s.total} ${a.n} ${t1.n + t2.n}');
  print(log.entries);
  print(log.text);
}
",
        "4 6 9 0\n1 4 11\n30 4 3\n11\nbox 3;named 9;plain 3;two 12;sum 30;arrow 4;small 1;i0;big 2;i0;i1;\n",
    );
}

/// A generative constructor that redirects with `: this(…)` or
/// `: this.named(…)` builds what its target builds, with every argument it
/// passes and the target's defaults for the rest (#719)
/// ([FLAVOR-DART-CONSTRUCTOR-REDIRECT]).
#[test]
fn redirecting_constructors_pass_every_argument_to_their_target() {
    assert_flavored_output(
        "dart_ctor_redirects",
        "dart",
        r"
class Box {
  final int x;
  final bool flag;
  final String label;
  const Box({required this.x, this.flag = false, this.label = 'box'});
  const Box.flagged({required int x}) : this(x: x, flag: true);
  const Box.zero() : this(x: 0);
  const Box.labelled(String label, int x) : this.named(label, x * 2);
  const Box.named(String label, int x) : this(x: x, label: label);
}

class Point {
  final int x;
  final int y;
  Point(this.x, this.y);
  Point.diagonal(int v) : this(v, v);
  Point.origin() : this.diagonal(0);
}

class Counter {
  int n;
  Counter(this.n);
  Counter.zero() : this(0);
  void bump() { n += 5; }
}

void main() {
  const b = Box.flagged(x: 7);
  print('${b.x} ${b.flag} ${b.label}');
  final z = Box.zero();
  print('${z.x} ${z.flag} ${z.label}');
  final l = Box.labelled('hi', 4);
  print('${l.x} ${l.flag} ${l.label}');
  final d = Point.diagonal(3);
  print(d.x + d.y);
  final o = Point.origin();
  print('${o.x},${o.y}');
  final c = Counter.zero();
  c.bump();
  c.bump();
  print(c.n);
}",
        "7 true box\n0 false box\n8 false hi\n6\n0,0\n10\n",
    );
}
