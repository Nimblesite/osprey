use super::assert_dart_project;

const FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_mutable_store"
entry = "test/library_test.dart"
source_roots = ["."]
dart_sources = ["lib/src/data/author.dart", "lib/src/data/book.dart", "lib/src/data/library.dart", "test/library_test.dart"]
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        ".dart_tool/package_config.json",
        r#"{
  "configVersion": 2,
  "packages": [
    {"name": "bookstore", "rootUri": "../", "packageUri": "lib/"}
  ]
}"#,
    ),
    (
        "lib/src/data/author.dart",
        r"
import 'book.dart';

class Author {
  final int id;
  final String name;
  final books = <Book>[];

  Author(this.id, this.name);
}
",
    ),
    (
        "lib/src/data/book.dart",
        r"
import 'author.dart';

class Book {
  final int id;
  final String title;
  final Author author;
  final bool isPopular;
  final bool isNew;

  Book(this.id, this.title, this.isPopular, this.isNew, this.author);
}
",
    ),
    (
        "lib/src/data/library.dart",
        r"
import 'author.dart';
import 'book.dart';

final libraryInstance = Library()
  ..addBook(
    title: 'Left Hand of Darkness',
    authorName: 'Ursula K. Le Guin',
    isPopular: true,
    isNew: true,
  )
  ..addBook(
    title: 'The Lathe of Heaven',
    authorName: 'Ursula K. Le Guin',
    isPopular: false,
    isNew: false,
  );

class Library {
  final List<Book> allBooks = [];
  final List<Author> allAuthors = [];

  void addBook({
    required String title,
    required String authorName,
    required bool isPopular,
    required bool isNew,
  }) {
    var author = allAuthors.firstWhere(
      (author) => author.name == authorName,
      orElse: () {
        final value = Author(allAuthors.length, authorName);
        allAuthors.add(value);
        return value;
      },
    );
    var book = Book(allBooks.length, title, isPopular, isNew, author);

    author.books.add(book);
    allBooks.add(book);
  }

  Book getBook(String id) {
    return allBooks[int.parse(id)];
  }

  List<Book> get popularBooks => [
    ...allBooks.where((book) => book.isPopular),
  ];

  List<Book> get newBooks => [...allBooks.where((book) => book.isNew)];
}
",
    ),
    (
        "test/library_test.dart",
        r"
import 'package:bookstore/src/data/library.dart';

void main() {
  final library = Library();
  library.addBook(
    title: 'Left Hand of Darkness',
    authorName: 'Ursula K. Le Guin',
    isPopular: true,
    isNew: true,
  );
  library.addBook(
    title: 'Too Like the Lightning',
    authorName: 'Ada Palmer',
    isPopular: false,
    isNew: true,
  );
  library.addBook(
    title: 'Kindred',
    authorName: 'Octavia E. Butler',
    isPopular: true,
    isNew: false,
  );
  library.addBook(
    title: 'The Lathe of Heaven',
    authorName: 'Ursula K. Le Guin',
    isPopular: false,
    isNew: false,
  );
  print(
    '${library.allAuthors.length}|'
    '${library.allAuthors.first.books.length}|'
    '${library.allBooks.length}|'
    '${library.allBooks.first.author.name}|'
    '${library.getBook('2').title}|'
    '${library.popularBooks.length}|'
    '${library.newBooks.length}|'
    '${libraryInstance.allBooks.length}',
  );
}
",
    ),
];

/// [FLAVOR-DART-CLASSES]
#[test]
fn dart_mutable_store_shares_object_identity_and_list_mutations_gc_and_arc(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project(
        "osprey_dart_mutable_store",
        FILES,
        "3|2|4|Ursula K. Le Guin|Kindred|2|2|2\n",
    )
}

fn assert_single_dart_main(
    name: &str,
    main_dart: &str,
    expected: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let toml = format!(
        "[project]\nname = \"{name}\"\nentry = \"main.dart\"\nsource_roots = [\".\"]\ndart_sources = [\"main.dart\"]\n"
    );
    assert_dart_project(
        &format!("osprey_{name}"),
        &[("osprey.toml", &toml), ("main.dart", main_dart)],
        expected,
    )
}

const COMPOUND_ASSIGN_PROGRAM: &str = r"
class Counter {
  int value;
  int? label;

  Counter(this.value, this.label);

  void bump(int delta) {
    this.value += delta;
  }
}

class ChangeNotifier {
  const ChangeNotifier();
  void notifyListeners() {
    print('notify');
  }
}

class Tally extends ChangeNotifier {
  int count;
  int shown = 0;
  final String label;
  Tally({this.count = 2, this.label = 'c'});

  void sync(int v) {
    shown = count = v;
  }

  void tick() {
    count++;
    notifyListeners();
  }

  int doubled() => count * 2;
}

class Cache {
  List<int>? items;
  int last = 0;

  int size() {
    return (items ??= [1, 2, 3]).length;
  }

  int store(int next) {
    return last = next;
  }
}

int lookup(Map<String, int> memo, String key) {
  return (memo[key] ??= key.length) as int;
}

class Registry {
  final Map<String, int> paths = <String, int>{};
  final List<int> marks = [0, 0];
  int hits = 0;

  void add(List<String> names) {
    for (final name in names) {
      paths[name] = name.length;
    }
  }

  void bump() {
    try {
      hits = hits + 1;
      marks[1] += 5;
    } finally {
      this.paths['z'] = hits;
    }
  }
}

class Info {
  final int n;
  const Info({this.n = 0});
}

class Provider extends ChangeNotifier {
  final Info value;
  Provider({this.value = const Info()});
  int read() => value.n;
}

Counter makeCounter() {
  return Counter(1, null)
    ..value = 10
    ..value += 5
    ..label ??= 42;
}

void main() {
  final c = makeCounter();
  c.bump(3);
  c.value -= 2;
  c.value *= 2;
  c.label ??= 99;

  var nums = <int>[1, 2, 3];
  nums[1] = 20;
  nums[2] += 7;

  var scores = <String, int>{'a': 1};
  scores['b'] = 2;
  scores['a'] ??= 99;
  scores['c'] ??= 3;
  scores['b'] += 8;

  print('${c.value}|${c.label!}|${nums[0]},${nums[1]},${nums[2]}|${scores['a']!},${scores['b']!},${scores['c']!}');

  final a = Tally();
  final b = Tally(count: 10, label: 'b');
  b.tick();
  b.notifyListeners();
  print('${a.label} ${a.count} ${b.label} ${b.count} ${b.doubled()}|${Provider(value: const Info(n: 7)).read()} ${Provider().read()}');
  var p = 1;
  var q = 2;
  p = q = 5;
  if (p > 0) {
    p = q = p + 4;
  }
  a.sync(q);
  print('$p $q ${a.shown} ${a.count}');
  final cache = Cache();
  print('${cache.size()} ${cache.store(7)} ${cache.last}');
  cache.items = [4];
  var memo = <String, int>{'a': 9};
  print('${cache.size()} ${lookup(memo, 'a')} ${lookup(memo, 'abc')}');
  final registry = Registry();
  registry.add(['ab', 'cde']);
  registry.bump();
  registry.bump();
  print('${registry.paths['ab']!} ${registry.paths['cde']!} ${registry.paths['z']!} ${registry.hits} ${registry.marks[1]}');
}
";

/// [FLAVOR-DART-CLASSES] [FLAVOR-DART-CHAINED-ASSIGN]
#[test]
fn dart_compound_member_local_index_and_cascade_writes_gc_and_arc(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_single_dart_main(
        "dart_compound_assign",
        COMPOUND_ASSIGN_PROGRAM,
        "32|42|1,20,10|1,10,3\nnotify\nnotify\nc 2 b 11 22|7 0\n9 9 9 9\n3 7 7\n1 9 3\n2 3 2 2 10\n",
    )
}

/// [FLAVOR-DART-CST]
#[test]
fn dart_set_literals_and_scoped_var_blocks_gc_and_arc() -> Result<(), Box<dyn std::error::Error>> {
    assert_single_dart_main(
        "dart_set_blocks",
        r"
Set<String> passSet(Set<String> items) => items;

void main() {
  final typed = <String>{'a', 'b'};
  final Set<String> echoed = passSet(typed);
  final untyped = {10, 20, 30};
  final x = 1;
  {
    final x = 99;
    print('inner=$x');
  }
  print('${typed.length}|${untyped.length}|${listLength(echoed)}|outer=$x');
}
",
        "inner=99\n2|3|2|outer=1\n",
    )
}

/// A user class's own `add`/`clear` called through a field dispatches to that
/// class, not to `List.add` (#768); a real `List` field's `add` still mutates
/// in place ([FLAVOR-DART-CLASSES]).
#[test]
fn dart_user_add_and_clear_through_fields_dispatch_to_the_class_gc_and_arc(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_single_dart_main(
        "dart_user_add_through_field",
        r"
class Holder {
  final void Function() callback;
  const Holder(this.callback);
}

class Queue {
  List<Holder> held = const <Holder>[];
  int cleared = 0;
  void add(Holder h) { held = [...held, h]; }
  void clear() { held = const <Holder>[]; cleared++; }
  void fire() { for (final h in held) { h.callback(); } }
}

class Bag {
  List<int> items = [];
  int sum = 0;
  void add(int n) { items.add(n); sum += n; }
}

class Watch {
  final Queue queue;
  final Bag bag;
  int seconds = 0;
  List<int> marks = [];
  Watch(this.queue, this.bag);
  void start() {
    queue.add(Holder(() { seconds = seconds + 1; }));
    bag.add(4);
    marks.add(seconds);
  }
  void reset() {
    queue.clear();
    marks.clear();
  }
}

void main() {
  final q = Queue();
  final b = Bag();
  final w = Watch(q, b);
  w.start();
  q.fire();
  q.fire();
  print(w.seconds);
  w.start();
  q.fire();
  print('${w.seconds} ${q.held.length} ${b.sum} ${b.items.length} ${w.marks.length}');
  w.reset();
  q.fire();
  print('${w.seconds} ${q.held.length} ${q.cleared} ${w.marks.length}');
  w.queue.add(Holder(() { w.seconds = 100; }));
  w.bag.add(6);
  q.fire();
  print('${w.seconds} ${b.sum} ${b.items}');
}
",
        "2\n4 2 8 2 2\n4 0 1 0\n100 14 [4, 4, 6]\n",
    )
}

/// #706: a subclass of a concrete class with initialized fields inherits
/// those fields and the methods that write them, overrides included, beside
/// its own fields and constructor parameters.
#[test]
fn dart_subclasses_inherit_a_concrete_base_with_fields() {
    super::effect_execution::assert_flavored_output(
        "dart_inherit_fields",
        "dart",
        r"
class Base { int _v = 0; final List<String> log = []; int get v => _v; void put(int x) { _v = x; log.add('put $x'); } }
class Derived extends Base { }
class Holder { final Derived d; Holder(this.d); void go() { d.put(5); } }
class Keyed extends Base {
  final String key;
  Keyed(this.key);
  String show() => '$key=$v ${log.length}';
}
class Twice extends Base {
  @override
  void put(int x) { _v = x * 2; }
}
class Counter { int count = 0; String label = 'c'; void inc() { count++; } }
class Named extends Counter {
  int extra = 1;
  void both() { inc(); extra = extra * 2; }
  @override
  void inc() { count = count + 10; }
}
void main() {
  final h = Holder(Derived()); h.go(); print('${h.d.v} ${h.d.log}');
  final b = Base(); b.put(3); print(b.v);
  final k = Keyed('a'); k.put(4); k.put(6); print(k.show());
  final t = Twice(); t.put(7); print('${t.v} ${t.log.length}');
  final ks = [Keyed('x'), Keyed('yy')];
  for (final e in ks) { e.put(e.key.length); }
  print(ks.map((e) => e.show()).join(','));
  final n = Named(); n.both(); n.both(); print('${n.count} ${n.extra} ${n.label}');
  final c = Counter(); c.inc(); print(c.count);
}",
        "5 [put 5]\n3\na=6 2\n14 0\nx=1 1,yy=2 1\n20 4 c\n1\n",
    );
}
