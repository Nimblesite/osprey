# Dart Flavor Syntax

**Status: implemented, with known gaps.** Dart 3 syntax compiled by Osprey, with no Dart VM. The Flutter port built on it is [Nimblesite/flosprey](https://github.com/Nimblesite/flosprey). Open gaps are the [Dart flavor issues](https://github.com/Nimblesite/osprey/issues?q=is%3Aissue+is%3Aopen+%22Dart+flavor%22); `dart:core` calls that still return a fixed value are listed in [#518](https://github.com/Nimblesite/osprey/issues/518).

## How Dart becomes Osprey — [FLAVOR-DART-MAP]

Osprey has no objects, no mutation, no `null` and no exceptions. The Dart frontend parses a `.dart` file into a Dart syntax tree, then rewrites each Dart feature into something Osprey already has. The result is the ordinary Osprey syntax tree (`osprey_ast::Program`). Nothing after that step knows the source was Dart.

**The rule:** every Dart feature is handled by rewriting inside `src/toolchain/crates/osprey-syntax/src/dart/`. The Osprey syntax tree never gains a class, a mutable field, a subtype or any other Dart idea.

| You write in Dart | The frontend rewrites it to | Details |
| --- | --- | --- |
| A class with only `final` fields | A record type. Each method is a function `Class_method` whose first parameter is `this` | [FLAVOR-DART-CLASSES], [FLAVOR-DART-METHODS] |
| A class whose methods assign its fields (a setter, `_n++`, `xs[i] = v`) | A store. The object is a number naming a slot; the fields live in an effect handler, `Class_Store`, with `alloc`, `read` and `write`. `Class_Store_run` installs the handler | [FLAVOR-DART-CELLS] |
| `obj.prop = v`, `obj.prop += v` on a setter | A call of the setter function | [FLAVOR-DART-METHODS] |
| A static field or top-level variable that is assigned | One cell in an effect handler with `get` and `set` | [FLAVOR-DART-CLASS-STATIC-SCOPE] |
| `sealed class` with subclasses | One union type; each subclass is a variant | [FLAVOR-DART-CLASSES] |
| `abstract class` with subclasses | One record for the whole family: the fields plus one closure per method. Each constructor fills in its own class's closures | [FLAVOR-DART-SUBCLASS] |
| A class with only `static` members | A module | [FLAVOR-DART-CLASSES] |
| `enum` | A union of unit variants `Name_a`, `Name_b` | [FLAVOR-DART-CLASSES] |
| A constructor | A record literal, or a function `Class_ctorName` for a named or factory constructor | [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS] |
| `extension E on T` | Functions `E_method` whose first parameter is `this` | [FLAVOR-DART-EXTENSIONS] |
| `T?`, `null`, `??`, `?.`, `!` | `Option<T>`, `None`, and matches on it | [FLAVOR-DART-NULLABLE] |
| `throw`, `try`/`catch`, `assert` | An abort effect (`DartThrow`) and a handler | [FLAVOR-DART-THROW] |
| `State<W>`, `setState` | An effect that keeps the state's fields between builds | [FLAVOR-DART-STATE] |
| A function-typed field (`VoidCallback`) | A function with a closed effect row listing the project's Dart runtime effects | [FLAVOR-DART-FIELD-ROWS] |
| `x = v`, `x += v`, `x++` on a local | A new binding that shadows the old one | [FLAVOR-DART-FUNCTIONS] |
| `if`, `?:`, `switch` | `match` | [FLAVOR-DART-CONTROL] |
| `async`, `await`, `Future<T>` | Dropped; `Future<T>` is `T` | [FLAVOR-DART-ASYNC] |
| `int` `+ - *`, double `/` | `wrapAdd`, `wrapSub`, `wrapMul`, `floatDiv` | [FLAVOR-DART-ARITH] |
| `import`, `export`, `part` | Osprey imports of the library's module | [FLAVOR-DART-INTEROP] |

### Who installs the handlers — [FLAVOR-DART-ENTRY]

Stores, cells and `State` scopes are effect handlers, so something must install them.

- A Dart `main` runs under all of them and under a handler that reports an uncaught `throw` and ends the program with exit status 255, as `dart run` does. An `int main` gives its own value as the status; any other `main` that completes gives 0.
- A `main` written in another flavor runs under all of them too, and keeps its own result. It decides what a Dart `throw` means with its own `handle dart_core::Errors::DartThrow`.
- Any other function a host calls, such as a C export of a library target, calls `dartRun (\() => work)`. The compiler declares `dartRun` once in each namespace whose non-Dart code calls it, unless that namespace declares its own; a call inside a module of the namespace reaches it. It runs `work` under every store, cell and `State` scope of the project and returns what `work` returns. It names no class, so a class that gains mutable state breaks no host.

A store handler performs no effect of its own. Reading a slot the store never handed out throws `DartThrow` in the Dart code that reads it, so only code that touches a mutable object can throw for it.

## One language, no Dart VM — [FLAVOR-DART-BOUNDARY]

After lowering, project assembly, type inference, effect checking, memory management and code generation never inspect the source flavor ([FLAVOR-BOUNDARY]). A compiled program has no Dart VM, isolate, event loop, `Future`/`Stream` runtime, Flutter C++ engine or `pub` dependency. Osprey's types, error model, effects and memory backends (GC and ARC) keep their meaning, and nothing panics, aborts or exits ([FAILURE-EXPLICIT]).

## Source selection — [FLAVOR-DART-SELECT]

The extension is **`.dart`**, the CLI spelling is `--flavor dart`, and the source marker is `// osprey: flavor=dart`. The shared selection precedence is unchanged: explicit override, leading flavor marker, extension, then Default. A marker/extension conflict is an error unless an explicit override resolves it.

Because `.dart` is a common extension, project discovery is opt-in ([FLAVOR-PYTHON-SELECT], [FLAVOR-TS-SELECT]). An optional `[project].dart_sources` list in `osprey.toml` names Dart-flavor files as literal paths relative to the manifest inside a declared source root. Only listed files and a `.dart` entry explicitly named by the manifest are discovered. Each file resolves its own flavor, so a project may combine `.osp`, `.ospml`, `.py`, `.ts` and `.dart` files together.

When the project has a local [Dart package configuration](https://github.com/dart-lang/language/blob/main/accepted/2.8/language-versioning/package-config-file-v2.md) at `.dart_tool/package_config.json`, selected files inside a configured package URI directory take their library identity from the package name and the path relative to that directory. Relative imports and `package:` imports and exports can then address those libraries across the selected source set. The configuration supplies identities and does not select further source files.

### Library re-exports — [FLAVOR-DART-REEXPORT]

An unqualified import of an unannotated Dart library under `lib/` sees public declarations re-exported within the same package. The frontend normalizes relative paths and carries `show` and `hide` filters through transitive re-exports. Cycles terminate and multiple paths contribute the union of their visible names. An unaliased import with `show` selects names from both the library's declarations and those re-exports. Conditional exports, alias imports of re-exports, and compiler-generated helpers for filtered class exports remain open.

### Library parts — [FLAVOR-DART-PARTS]

A selected library can declare other selected files in the same package with `part 'uri';`. Each file must identify its owner with `part of 'uri';` or with the owner's declared Dart library name. A part may belong to one library and uses the owner's imports and private declarations. The Dart frontend joins the selected sources in directive order and lowers one Osprey module. Dart frontend diagnostics retain the physical part filename and line. Later compiler diagnostics use the joined library's source positions.

## The dart:core module — [FLAVOR-DART-CORE]

Calls on Dart's core types (`String`, `Uri`, `List` and the other `dart:core` and `dart:async` names) lower to one Osprey module, `dart_core::Core`, compiled into every Dart batch. Each call returns what the Dart SDK returns for the same input: `Uri.resolve` merges paths and removes dot segments as [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986#section-5.2) does, `List.generate` calls its generator for every index in order, and `substring` with a range outside the string throws the `RangeError` Dart throws. The module is not the user's code, so the analyzer reports none of its lines. Tests check this module against `dart run` output.

A member the program's own class declares, or inherits, always wins over a core one of that name: `job.cancel()` calls the `cancel` of `Job` (#892).

What Osprey cannot answer yet is refused where the program asks for it, with what to write instead, and never answered with a made-up value (#518): every member of `RegExp`, `Stream`, `StreamController` and `StreamSubscription`, `Completer.complete`, `Iterator.moveNext`, `Future.catchError`, and objects of `Expando` and `SplayTreeMap`. `identical` compares values, never objects ([FLAVOR-DART-EQUALITY](#equality--flavor-dart-equality), [#811](https://github.com/Nimblesite/osprey/issues/811)). One answer is still not Dart's: `hashCode` of an object without its own is always `0`, which Dart allows but never gives.

### Text literals — [FLAVOR-DART-TEXT]

A text literal is the text Dart reads from it.

| Written | What it is |
| --- | --- |
| `\n` `\r` `\t` `\b` `\f` `\v` | The control character |
| `\x41`, `\u00e9`, `\u{1F600}` | The character with that code. `\uD83D\uDE00`, the two halves UTF-16 writes, is one character |
| `\` before anything else | That character |
| `r'\n'` | The text as it is written |
| `'''` or `"""` | Every line up to the next one. A first line that is blank is left out, and a line ends with `\n` whatever the file uses |
| `${…}` | An expression, whose own texts may hold quotes and braces: `'${m['}']}'` |

Refused: the character of code 0, where an Osprey string ends, half a character such as `'\uD83D'`, and a code past `\u{10FFFF}`. [Dart strings](https://dart.dev/language/built-in-types#strings)

### Text counted in code units — [FLAVOR-DART-STRINGS]

Dart counts text in UTF-16 code units and an Osprey string counts bytes, so `length`, `substring`, `indexOf`, `lastIndexOf` and `startsWith` with a start turn units into bytes and back: `'héllo'.length` is 5, and an emoji counts as 2. An Osprey string holds whole characters. A `substring` that would cut an emoji in two throws a `RangeError`, where Dart answers half a character, and `split('')` gives an emoji as one piece, where Dart gives two halves. `toUpperCase` and `toLowerCase` change the letters `a` to `z` only ([#903](https://github.com/Nimblesite/osprey/issues/903)).

Finding unit `n` reads the text from its start, 512 bytes at a time, so a loop that takes `text.substring(i, i + 1)` for every `i` takes time that grows with the square of the length: about a second for 130,000 characters. `text.split('')` reads it once.

### Core classes written in Dart — [FLAVOR-DART-CORE-CLASSES]

`StringBuffer` and `Random` are objects that change, so they are Dart classes themselves: a program that names one gets its source as the module `dart_core::Classes`. Two names for one buffer, a buffer in a field and a buffer given to a function then all see each other's writes, exactly as for a class the program declares. A program that declares a class of that name uses its own. `write(x)` writes what `'$x'` shows. `Random(seed)` gives the same numbers for the same seed, though not the numbers of a particular Dart SDK, which Dart does not promise either.

## Concrete syntax and parser — [FLAVOR-DART-CST]

The compiler parses Dart 3 in process with a hand-written lexer and recursive-descent parser in `src/toolchain/crates/osprey-syntax/src/dart/` (zero extra third-party crates). Recursive descent is bounded by the shared `MAX_SYNTAX_DEPTH` (512); deeper nesting returns `syntax nesting limit exceeded` at the offending position without recursing past the limit. Positions are 1-based lines and 0-based byte columns.

- Leading `///` and `/** ... */` comments attach as `DocComment` to the following declaration ([FLAVOR-DART-DOCS]).

### Doc comments — [FLAVOR-DART-DOCS]

A doc block is a run of `///` lines, or one `/** ... */` comment, on consecutive lines; a blank line or an ordinary comment ends it. A block documents the declaration that starts right after it, past any annotations: a method's doc never reaches the next class. A field's block documents the field. In a `// osprey: module=` file, the first block above the first declaration that is not that declaration's own documents the module, so a module header doc is written as its own block, separated from the next declaration's doc by a blank line. Every lowered form keeps its source doc: typedefs, abstract, derived, sealed and mutable classes, sealed subclasses and their fields (`osprey-syntax/src/dart/docs.rs`).
- Annotations (`@override`, `@immutable`, `@protected`, `@pragma(...)`) are accepted on declarations, members and parameters.
- Single-quoted, double-quoted, raw (`r'...'`), and triple-quoted strings are supported, including Dart interpolation (`'$ident'`, `'${expr}'`) lowered directly to `Expr::InterpolatedStr`.

### Ordering operators — [FLAVOR-DART-ORDERING]

Dart class declarations for `operator <`, `operator <=`, `operator >` and `operator >=` lower to ordinary instance methods. The frontend dispatches to the declared method when the left operand is a constructor call or a static field with a declared class type. Numeric comparisons use the existing binary expressions. Dispatch through locals, parameters and inherited declarations requires further Dart static type information.

### Integer bit masks — [FLAVOR-DART-BITWISE]

Integer `&`, `^`, `|` and unary `~` lower to Osprey's corresponding bitwise builtins. The parser applies `&` before `^` and `|` and binds unary complement before the binary operators. Boolean and class operator dispatch remain open.

### Integer shifts — [FLAVOR-DART-SHIFTS]

The Dart frontend lowers integer `<<`, `>>` and `>>>` to the existing word shifts. Adjacent angle tokens form a shift in expression position and retain their individual roles when closing nested type arguments. Shifts associate to the left and bind between addition and bitwise conjunction. The frontend evaluates each operand once, left to right, and performs a declared `control abort -> never` range-error effect for a negative count ([FLAVOR-DART-THROW](#abort-effects-and-throw--flavor-dart-throw)). Counts of at least 64 use the saturated word result. Shift assignments and overloaded shifts remain open.

### Local declarator lists — [FLAVOR-DART-LOCAL-DECLARATORS]

A local declaration can introduce several comma-separated names, with or without an explicit type. Each declarator inherits the declared type and lowers in source order, so later initializers can read earlier values. Each nullable declarator without an initializer starts as `null`; a non-nullable declarator without one follows the existing local assignment lowering.

### List spreads — [FLAVOR-DART-LIST-SPREAD]

List literals may mix ordinary elements and `...values` spreads of a `List<T>`. A `...?values` spread of a `List<T>?` contributes no elements when the value is `null`. The frontend lowers these forms to ordered list concatenation and preserves an explicit list element type. A spread is read when it is reached: `[...b.l, b.up(3), b.l.length]` holds the items `b.l` had before `up` ran (#924).

### Conditional list elements — [FLAVOR-DART-LIST-CONDITIONALS]

A list literal may include `if (condition) element` with an optional `else element`. Conditions execute once in source order. Only the selected element contributes values, and a missing `else` contributes an empty list. Each branch can be an ordinary element, a spread, an iteration or another conditional element. Pattern conditions and conditional set elements remain open; map literals take the same elements ([FLAVOR-DART-MAP-ELEMENTS]).

### List iteration elements — [FLAVOR-DART-LIST-FOR-IN]

A list literal may include `for (final value in values) element`, or use a typed declaration or `var` for the loop variable. The list-backed iterable evaluates once before the binding enters scope. Each item contributes its element in iteration order. A conditional body can omit items, a spread can contribute several, and iteration elements can nest. `for (var i = 0; i < n; i++) element` counts, up or down, by any step; another C-style header is refused. An item keeps the type it has inside every loop around it, so `[for (final row in rows) [for (final cell in row) Cell(cell)]]` shows its cells as they show themselves, also in the callback of `map`. Assignment into existing variables and a pattern as the loop variable remain open.

### Map literal elements — [FLAVOR-DART-MAP-ELEMENTS]

A map literal may mix `key: value` entries with `...map` and `...?map` spreads, `if`/`else` elements and both forms of iteration element, nested as in a list. Each entry contributes a one-entry map and each spread its map, collected in source order through the list forms above, then merged left to right, so a later entry for a key replaces an earlier one. The type of a literal that names none comes from all of its entries, so `{'a': 1, 'b': [2]}` is a map of `Object` values: `int`, `double`, `bool`, `String`, `List`, `Map` and `null` values and objects mix in one map (#918). A `null` held in a map reads as `null`: `m[k] == null`, `m[k] ?? d` and `m[k] ??= d` treat it as they treat a missing key, and `containsKey` tells the two apart. A cast (`m[k] as Point`) gives back a map or an object; showing one held beside values of another type raises `UnimplementedError`. A lookup in a value typed `Object` or `dynamic` finds the map when the program runs. It reads maps with text keys whose values are numbers, booleans, texts, `null` or `dynamic`, and raises `UnimplementedError` for any other value and Dart's `NoSuchMethodError` for `null`. A `...?map` of a `null` map contributes nothing. `length`, `isEmpty` and `isNotEmpty` of a `Map` read its size. Null-aware entries (`?key: value`) remain open. Tested under GC and ARC by `dart_list_iteration_preserves_order_and_lexical_scope`.

### List iteration — [FLAVOR-DART-FOR-IN]

Synchronous `for (final x in values)` and the typed or `var` declaration forms can iterate a `List<T>`. The iterable is evaluated once. Each item is visited in list order until the body returns from the enclosing function. If the list ends without a return, the statements following the loop run. Assignments to local bindings, nested loops, switches and loop-control jumps in the body remain unsupported.

### Guarded switch expressions — [FLAVOR-DART-SWITCH-GUARDS]

An expression arm can bind the selector with `var name` or `final name` and limit a match with `when condition`. The selector is evaluated once. The frontend checks patterns and guards in source order, scopes bindings to their own arm, and evaluates the first accepted arm's body. This lowering currently requires a final unguarded catch-all pattern when a switch contains guards.

### Logical-or switch patterns — [FLAVOR-DART-SWITCH-OR]

Dart switch alternatives separated by `||` lower to Osprey's existing or-pattern ([PATTERN-OR-SYNTAX]). Parentheses group alternatives. Each alternative must bind the same names, and the alternatives together contribute to exhaustiveness. A guarded arm checks its guard once after a pattern matches.

### Positional record switch patterns — [FLAVOR-DART-RECORD-PATTERNS]

Positional record literals lower to Osprey's existing tuple fields. The frontend distinguishes `(value,)` from the grouped expression `(value)` and evaluates the fields once in source order. Switch statements and expressions match positional record patterns structurally. A `null` pattern matches an absent nullable value. In a positional selector literal, `final T name` binds a slot when its known Dart type matches `T`. The binding is local to its arm, including its guard. Named records, record type annotations, and typed patterns requiring runtime narrowing remain open.

### Contextual enum shorthand — [FLAVOR-DART-ENUM-SHORTHAND]

A dot-prefixed enum constant in a typed local declaration uses that declaration's enum type. A dot-prefixed switch pattern uses the declared enum type of the scrutinee when the scrutinee is a local, a parameter, or an instance field. Each member must exist on that enum. Other shorthand contexts and constructor shorthands remain open. [Dart dot shorthands](https://dart.dev/language/dot-shorthands)

### Setter cascades in local declarations — [FLAVOR-DART-CASCADE-ASSIGN]

A local initializer such as `final value = receiver()..property = rhs();` evaluates the receiver once, keeps it in the local binding, and executes each cascade step in source order. A setter step evaluates its right-hand side once and calls the declared setter. Reads and method calls in the chain use the same receiver. Setter cascades in other expression positions and writes to fields without a declared setter still produce diagnostics. [Dart cascade notation](https://dart.dev/language/operators#cascade-notation)

### Arrow closures whose result is discarded — [FLAVOR-DART-VOID-ARROW]

Where a callback's result is discarded, an arrow body `=> e` runs as the statement `e;`. That holds for the callback of a list's or map's `forEach` and for a closure passed where the declared function type returns `void`. So `xs.forEach((x) => total = total + x)` assigns `total`, as `{ total = total + x; }` does, and the same goes for a compound write, a field write, an index write and `n++`. A field written only this way still makes its class mutable. Where the function type gives a value back, `() => n = n + 1` returns what it assigns. A closure with a block body that returns nowhere drops the value of its last statement as well: `() { next(1); }` is a `void Function()` whatever `next` answers.

### The `call` of a function — [FLAVOR-DART-FUNCTION-CALL]

`f.call(x)` is `f(x)`, `f?.call(x)` is that call when `f` is not `null`, and `f.call` without arguments is `f` itself, wherever `f` stands: a local, a parameter, a field, an answer. The parser writes it so, so everything after it sees a call: the types, and every rule about what a call changes or reads.

A program that declares a `call` of its own, as a method, a field, an extension's member, a top-level function or a variable, keeps `call` as it is written, and an object's `a.call(x)` runs its method. There, `call` of a value that is no such object is refused, and the message asks for `f()`. Tested in `dart_flavor/function_calls.rs`. [Dart: callable objects](https://dart.dev/language/callable-objects)

### Calls through a function-typed field — [FLAVOR-DART-FIELD-CALL]

`o.field(a)` where `field` is an instance field of `o`'s class, or of a class it extends, reads the field and calls the function it holds. It is the same call as `final f = o.field; f(a)`, whether the class is `const`, generic or mutable. A method of that name is called as a method. Inside the class, `this.field(a)` is that same call, and `this.field` reads the same field as the bare `field`, also where the class is mutable and its fields live in a store. The field wins over a core library method of the same name: `this.add(v)`, `ops.clear()`, `ops.cancel()` or `ops.map(v)` on a class with a function-typed field `add`, `clear`, `cancel` or `map` calls what the field holds, and is never taken for the `List`, `Timer` or `Stream` method. A real `List` field of a mutable class is still written through the class's store, as `items.add(v)` and as `this.items.add(v)` or `this.items.clear()`.

### Chained assignment statements — [FLAVOR-DART-CHAINED-ASSIGN]

The statement `a = b = v;` stores `v` in `b`, then in `a`. When `b` reads back without side effects (a variable, or a field of one), the frontend desugars it to the block `{ b = v; a = b; }`, whose assignments reach the code after it as Dart's do. An assignment a statement evaluates first, such as the receiver of `(cache ??= make()).length` or the whole value of `return last = next;`, is hoisted into a statement before the rest, which reads the target back (`target!` after `??=`, which Dart types as non-null). Its target must read back without side effects: a variable, a field of one, or an index of one by a variable. Other assignments used as values remain unsupported.

### Indexed cascade reads — [FLAVOR-DART-INDEX-CASCADE]

A cascade section may start with an index or follow a member with another selector, such as `rows..[row][column]`. Its postfix selectors use ordinary Dart expression lowering on the captured receiver. Where the list and its element type are known, the frontend unwraps the bounds-checked lookup, preserves the element's type, and performs a declared `control abort -> never` range-error effect on an invalid index ([FLAVOR-DART-THROW](#abort-effects-and-throw--flavor-dart-throw)). Reading a cascade section discards the selected value and preserves the original receiver.

### Declared index operators — [FLAVOR-DART-INDEX-OPERATORS]

A receiver whose class declares or inherits `operator []` or `operator []=` can invoke it through an index read or a statement-level assignment. The frontend resolves the receiver from declared types or supported constructor calls. Standalone class methods have class-qualified symbols. Vtable methods dispatch through the receiver, including through a variable declared as the base type. Assignments in local cascade initializers use the same setter and evaluate the receiver, index and value once in source order. Built-in shared storage writes, compound index assignments, and indexed writes in other cascade expression positions remain open.

### Contextual class modifiers — [FLAVOR-DART-CONTEXTUAL-KEYWORDS]

The Dart frontend recognizes `sealed` in the modifier sequence before `class`. Elsewhere it is parsed as an ordinary identifier, including as a declaration name and in expressions. [Dart keywords](https://dart.dev/language/keywords)

### Class static field scope — [FLAVOR-DART-CLASS-STATIC-SCOPE]

An unqualified name in a class can refer to a static field of its declaring class. Lexically bound names and instance fields take precedence where in scope. Qualified and unqualified references to the same static field use the same lowered binding. Method bodies copied into other classes retain their declaring class's static field scope.

### Enhanced enum instance members — [FLAVOR-DART-ENUM-MEMBERS]

An enum with payload-free cases can declare instance methods and getters after the case list. The cases lower to variants of the existing Osprey sum type. Member lowering binds `this` to the enum value and resolves bare case names in member expressions and switch patterns. Enum case arguments, fields and constructors lower only in the form [FLAVOR-DART-ENUM-FIELDS] describes; static members, setters, mixins, and interface clauses still produce diagnostics.

### Enum fields — [FLAVOR-DART-ENUM-FIELDS]

An enum may declare final instance fields without initializers and one unnamed, generative constructor without a body or initializer list whose positional parameters are exactly those fields as `this.field`. Every case then passes the field values positionally, as in `leaf('└─', 1)`. The parser desugars each field into a getter, `T get field => switch (this) { E.a => …, E.b => … }`, so the enum keeps its payload-free Osprey sum type and a field read matches on the case. Inside the enum's own members a bare field name reads that getter. Named or optional constructor parameters, factory or named constructors, and field initializers remain open.

### Direct named constructors — [FLAVOR-DART-DIRECT-NAMED-CONSTRUCTORS]

A non-generic class without a superclass can use a named generative constructor whose initializing formals assign every stored field. Supported constructors lower to the existing Osprey constructor expression (a body then runs on it, [FLAVOR-DART-CONSTRUCTOR-BODY]), with simple scalar defaults and omitted nullable arguments. Supplied argument expressions evaluate once in source order, including when written out of field order. An integer literal can initialize a declared double field. The built-in `double.infinity` and `double.negativeInfinity` lower to their floating-point constants. Dart constant interning remains open.

### Redirecting factories — [FLAVOR-DART-FACTORY-REDIRECT]

A named factory can forward positional and named arguments to a supported constructor in the same or another library. Both `factory` and `const factory` use the same forwarding path. The frontend checks argument shape and emits a typed function whose result uses the existing class representation. Optional arguments inherit scalar literal or implicit null defaults from the target. A public argument label can initialize a private field through the target's `this._field` formal. Compile-time constant identity, nonliteral defaults, import-prefixed targets, redirect chains, and unnamed factories remain open. [Dart redirecting factories](https://dart.dev/language/constructors#redirecting-factory-constructors) · [Dart private named parameters](https://dart.dev/language/constructors#private-named-parameters)

### Functions as values — [FLAVOR-DART-FUNCTION-VALUES]

A closure, a local function, a function kept in a variable or a field, and one passed as an argument all take named arguments by name. Osprey calls a function value by the place of each argument, so the frontend puts the named parameters of every function type, closure, local function and tear-off in the order of their names, and the named arguments of every call of one too. `f(b: 1, a: 2)` and `f(a: 2, b: 1)` are then the same call, also when the function lists `b` first. A tear-off of a function that lists them in another order is a closure that calls it by name. A local that only names a function from outside the program, such as `final snip = trim;`, takes the names that function has: `snip(text: 'a')` is refused as `trim(text: 'a')` is (#961). A call that leaves out an optional argument of a function value does not compile yet.

### Unnamed constructor tear-offs — [FLAVOR-DART-CONSTRUCTOR-TEAR-OFF]

`Class.new` produces a callable that constructs a value only when invoked. This lowering supports explicit unnamed constructors whose parameters are required positional field formals on a non-generic class without a superclass, as well as the field initializer constructors described in [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]. Other constructor signatures still produce diagnostics. [Dart constructor tear-offs](https://dart.dev/language/constructors#constructor-tear-offs)

### Generic function instantiation — [FLAVOR-DART-INSTANTIATION]

`f<T>` written as a value, without a call, instantiates a top-level generic function: `identity<E>` passed as an argument or bound to a local is the function `f` itself, and type inference supplies the type argument where the value is used, so the explicit arguments add no check. A generic type literal, such as `List<int>` or a class name with type arguments used as a value, still fails compilation as unsupported. [Dart generic function instantiation](https://dart.dev/language/generics#using-generic-methods)

### Constructor field initializers — [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]

An unnamed generative constructor on a concrete non-generic class can combine positional parameters and field formals with a list of field assignments. Direct calls accept optional positional parameters with scalar literal defaults or implicit null defaults for nullable parameters. Tear-offs require positional parameters without defaults. The frontend lowers the initializer expressions in the declaring library and evaluates them in source order before allocating the instance. Direct constructor calls and tear-offs share this lowering. A subclass follows [FLAVOR-DART-SUPER-VALUES](#values-passed-to-a-superclass--flavor-dart-super-values). A body on such a constructor runs as [FLAVOR-DART-CONSTRUCTOR-BODY] describes. Initializer assertions and declaration defaults combined with initializer lists remain open. [Dart initializer lists](https://dart.dev/language/constructors#use-an-initializer-list)

A subclass of a sealed class follows the same rule and answers its union. A class whose constructor gets no function of its own, such as a generic one, computes each initializer where it is built, from arguments that have already run once. An initializer reads the constructor's parameters and the class's statics, never a field being set, even one with a parameter's name. An initializer the frontend cannot evaluate is a diagnostic: a field never falls back to a default the source did not write.

### Names private to a library — [FLAVOR-DART-PRIVATE-NAMES]

A name that starts with `_` belongs to its library, the file and its parts. Two files may each have a `_count`, and neither sees the other's. When a class extends or mixes in one from another file, the body of an inherited method, the value a field is declared with and an initializer all read the names of the file they are written in. A private field or method of a class above, in another library, is a different member from one of the same name below: both are kept, each library reads its own, and neither overrides the other. A private named formal, `{this._label}`, is passed as `label:`. [Dart libraries](https://dart.dev/language/libraries)

### Values passed to a superclass — [FLAVOR-DART-SUPER-VALUES]

`Dog(String n) : super(n.toUpperCase(), legs: 4)` sets the fields of `Animal` that `Animal`'s constructor sets, from the values passed to it. The frontend runs the whole chain of constructors where the object is built, in Dart's order: the values the class declares its fields with, its constructor's initializers, the arguments of its `super(...)`, then the same for the class above. Fields a mixin declares follow the class's own, those of the last mixin first. Each value is computed once, and one that a formal such as `this.n` replaces still runs, as in Dart. It covers `super(...)` and `super.name(...)`, `super.x` formals, positional and named, a class that writes no `super` call, defaults of any class in the chain, field initializers and named constructors.

A constructor value, or the value a field is declared with, reads the names of the file it is written in, never a local of the code that builds the object. One that reads a name of its own library, such as a private constant, becomes a function there, so a class built in another file computes the same value.

Refused, never computed wrong:

- Building an object when its class has a superclass and either constructor has a body.
- A `super` call that reaches a redirecting constructor.
- A `super` call that passes a value to a class that is not abstract.
- A constructor value that reads a name which means something else where the object is built.

[Dart superclass constructors](https://dart.dev/language/constructors#pass-arguments-to-the-superclass)

### Locals assigned later — [FLAVOR-DART-DEFINITE-ASSIGNMENT]

`Rect r;` makes no value. When every path assigns `r` before anything can read it, in a plain statement, a nested block or both branches of an `if`, the local starts at that assignment. The frontend does not track assignment through a loop, a `switch`, a `try`, a closure or a branch that returns. A local assigned there starts as its type's zero value, which no read sees: Dart rejects a program that could read it first. A `late` local, or one of a class or function type, starts empty, and only a read that finds it empty throws `LateInitializationError: Local 'r' has not been initialized.` (#873). A `late` local that every path assigns first compiles to the same code as one without `late`. [Dart definite assignment](https://dart.dev/null-safety/understanding-null-safety#definite-assignment-analysis)

### Locals that wait for their first read — [FLAVOR-DART-LATE-LOCALS]

`late final size = load();` calls `load` at the first read of `size`, once, and never when nothing reads it or a write comes first (#908). The initializer sees what the variables around it hold at that read: with `late final sum = base + 10; base = 5;`, `sum` is 15. One that throws leaves the local empty, so the next read runs it again. Each time round a loop, and each call of the function, has a local of its own.

The local lowers to a value that may be missing and two local functions, one that every read calls and one that every write calls. A nullable local also has a `bool` that says whether it has a value, so a `null` that was assigned is not taken for a missing one. An initializer that calls nothing and reads nothing, such as `late final k = 5;`, runs where it is written, because nobody can tell. A `late` local that holds a function, or whose type is neither written nor known from its initializer, is refused when its initializer would have to wait. Tested under GC and ARC by `a_late_local_runs_its_initializer_once_at_the_first_read`, `a_late_initializer_sees_the_state_of_its_first_read` and `a_late_local_read_with_no_value_throws_for_every_type`.

### Locals a kept callback writes — [FLAVOR-DART-LOCAL-SLOTS]

`Tap(onTap: () { tapped = true; })` keeps a closure that may run after the block holding `tapped`, so `tapped` lives in the same store as a Dart object with a field that changes, and every read and write of it goes there. This applies to every local a closure writes ([FLAVOR-DART-LOCAL-CELLS](#locals-a-closure-writes--flavor-dart-local-cells)) and whose type is written or known from its initializer, as the lowering itself infers it. Each run of the block makes a new one, and the store frees them when the program ends. A local whose type is a function or names a type parameter still uses an effect cell, and storing such a closure is an error.

### Constructor bodies — [FLAVOR-DART-CONSTRUCTOR-BODY]

A generative constructor's body runs once, after every field is set, as in Dart. On a plain class whose constructor parameters are all `this.field` formals, the call site builds the record exactly as it would without the body, so a callback stored in a function-typed field keeps the effects of the function written there, then a function `C.dartBody` (or `C.dartBody_name` for `C.name`) runs the body on that record and answers it. A mutable-store class, which includes any class whose constructor body writes a field, runs the body in its allocation function. As in Dart, a `this.n` formal belongs to the initializer list, so `n` in the body is the field. Named constructors of other shapes run their bodies inside `C_name`. A body on a constructor with plain (non-field) parameters, a superclass or type parameters remains open. Building an object of a generic class, or of a class without a mutable store whose constructor takes a plain or `super.` parameter, is refused when that constructor has a body, because nothing would run it ([#875](https://github.com/Nimblesite/osprey/issues/875)). So is building an object when a constructor above its class has a body ([FLAVOR-DART-SUPER-VALUES](#values-passed-to-a-superclass--flavor-dart-super-values)). [Dart constructors](https://dart.dev/language/constructors)

### Showing values — [FLAVOR-DART-SHOW]

A value in a string interpolation, passed to `print` or asked for its `toString()` reads as Dart's `toString` would, chosen by its static type, written or inferred:

- A class shows its own `toString()`, or `Instance of 'C'`. A value typed as an abstract or sealed class shows as the class it is.
- An enum case shows as `E.case`.
- A `num` with a fraction shows as the `double` it is. A whole one that may have been an `int` or a `double` (a parameter, a field, a result, a `num` local that is written again) stops the program with an `UnimplementedError` that says so, because Dart writes `3` for one and `3.0` for the other (#909).
- A `double` shows with an exponent only from `1e+21` up and below `0.000001` (`1e-7`), and as `Infinity`, `-Infinity` or `NaN` where it is no number.
- Lists, sets and maps show as `[a, b]`, `{a, b}` and `{k: v}`, each element shown the same way.
- A lazy iterable, such as `m.keys`, `xs.map(f)` or `xs.reversed`, shows as `(a, b)`.
- A `T?` shows as its value does, or as `null`: `'${node?.next?.label}'` never shows the `Option` that carries it, whatever the chain after `?.` ends in.

The items of `xs.map(f)`, `xs.expand(f)`, `List.generate(n, f)`, `m.map(f)` and a collection `for` have the type of what `f`, or the item, answers when its parameters have the types they are given, whatever an outer name of the same spelling is. A function whose `return` is inside a loop, a `switch` or a `try` is not followed, nor is a local function value that is handed over by name.

A value held as `Object` or `dynamic`, or whose type the frontend cannot tell, is shown when the program runs. A number, a text, a boolean, an enum case, `null` and a list of numbers or booleans say what they are. An object, with fields or without, or a collection of anything else, does not say its class there, so the program stops with an `UnimplementedError` that says so. It printed `{ k: 1 }`. The same holds for an object that a function was given as an `Object` and throws, once a `catch (e)`, or the report of an exception nothing catches, asks for its text.

Refused when the program is compiled: the text of an `Iterable` that may be a list, such as a parameter or a local written with that type, since Dart shows a list with other brackets. `toList()` makes it one.

Not Dart's yet: an iterable whose text has 80 characters or more, which Dart shortens, stops the program. A set of numbers held as `Object` shows as `[1, 2]`, and a whole `num` held as `Object` as `3.0`. [Dart toString](https://api.dart.dev/dart-core/Object/toString.html)

### Redirecting constructors — [FLAVOR-DART-CONSTRUCTOR-REDIRECT]

A generative constructor whose initializer list is `: this(args)` or `: this.name(args)` builds exactly what its target builds: every argument it passes reaches the target, and the target's defaults fill the rest. [Dart redirecting constructors](https://dart.dev/language/constructors#redirecting-constructors)

### `dart:math` — [FLAVOR-DART-MATH]

`import 'dart:math'` and `import 'dart:math' as math` bring in no module. Each top-level function lowers to the Osprey builtin of the same meaning, called bare or through the prefix: `pow`, `sqrt`, `exp`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan` and `atan2` keep their names, `log` is `ln`, and `min`/`max` keep Dart's meaning for `int` and `double`. Each float function returns a `double`, so an `int` beside it in arithmetic widens as it does beside any `double`: `signum(x) * math.pow(2.0, 0.5)` is a `double` product (#731). A program's own function of the same name wins over the bare form. Its constants `pi`, `e`, `ln2`, `ln10`, `log2e`, `log10e`, `sqrt2` and `sqrt1_2` are `double` literals, bare or prefixed, unless the program declares the name itself. On an `int` or `double`, `sign`, `abs()` and `clamp(lo, hi)` keep the receiver's type. `clamp` evaluates the receiver and then each bound once, and raises Dart's `ArgumentError` (`Invalid argument(s): lo`) when `lo > hi`. An `int`'s `isEven` and `isOdd` test `% 2`, so a negative odd number is odd (#729).

### Classes named like their module — [FLAVOR-DART-MODULE-TYPES]

A Dart package names a file after its class: `hct.dart` declares `class Hct` and becomes module `Hct`. In another module of the same namespace, the bare name `Hct` resolves lexically to the sibling module before the imported type ([MODULES-RESOLUTION](0025-ModulesAndNamespaces.md)), so the lowering spells that class `Hct::Hct` there, in every type position and constructor call (#723).

### Modulo — [FLAVOR-DART-MODULO]

Dart `%` never returns a negative number: `-30 % 360` is `330` and `30 % -360` is `30`, for `int` and `double` alike. An `int` `%` by zero still raises `Arith.remainderByZero`; a `double` `%` by zero gives NaN, as in Dart. [Dart num %](https://api.dart.dev/dart-core/num/operator_modulo.html)

### Locals a closure writes — [FLAVOR-DART-LOCAL-CELLS]

A Dart closure captures a local by reference, so a write inside a lambda or local function is seen by every later read, inside the closure or after it. A local that a closure or local function writes (by assignment, a compound or `++`/`--` operator, an index write, or an in-place `List`/`Map` write) lowers to a single-slot effect cell: its declaration opens a handler over the rest of the block, every read performs `get` and every write performs `set`. Each run of the block gets its own cell, so a function called twice starts from a fresh value. A parameter or `for`-`in` variable a closure writes is first copied into such a local. A closure that only reads a local sees later writes to it too ([FLAVOR-DART-MIRRORED-LOCALS](#locals-a-closure-only-reads--flavor-dart-mirrored-locals)). An expression-bodied lambda whose body is a `void` collection write (`(x) => xs.add(x)`) writes as the statement form does.

### Locals a closure only reads — [FLAVOR-DART-MIRRORED-LOCALS]

In `int g() => a; a = 2;` the closure answers `2`, as it captures the variable and not its value (#899). When a local is assigned after a closure that reads it, the frontend keeps the local a plain binding and copies each new value into a slot of the mutable store, which is what the closure reads. A local no closure reads, or that nothing writes after the closure, has no slot. The variable of a `for` loop is a new one on every turn, so each closure keeps its own. A local that holds a function cannot be kept in a slot, so changing it after a closure that reads it is refused.

### Variables a host's calls share — [FLAVOR-DART-KEPT-CELLS]

Top-level variables and static fields live as long as the program. A host that enters Dart code many times, as a web page does on each event, sees what earlier entries wrote: `dartRun` loads every cell before the work and saves it afterwards.

### Sealed classes — [FLAVOR-DART-SEALED]

A sealed class is a union, and each direct subclass is one of its variants, not a type of its own. A declaration typed as the subclass holds a value of the union.

### Initialize once, on first read — [FLAVOR-DART-LAZY-CELLS]

A top-level variable or static field whose initializer is more than plain data (literals, and collections or operators over them) runs that initializer once, on first read, as Dart does. It is a static cell ([FLAVOR-DART-STATIC-CELLS]) whose slot holds `T?` and starts `null`; the getter runs the initializer, stores the value and returns it, and every later read returns the stored value. A read made before the first use runs nothing, so `final copy = counter;` captures `counter` at its first read, not at startup. Because the getter runs inside every cell's handler, one initializer may read a variable declared after it. A top-level `let` holds only a literal; any other plain-data initializer lowers to a function, since the entry's handler closures cannot capture a runtime binding.

### `late` fields — [FLAVOR-DART-LATE-FIELDS]

Dart accepts a non-nullable field that neither its initializer nor any constructor sets only when it is `late`, so a mutable class treats such a field as `late` (#704). Its store slot holds `T?` and starts `null`. Every write, from a method, a constructor body or a `List` write such as `add` or `clear`, stores the value. The getter returns it, so the field still reads as `T`; a read before the first write raises Dart's `LateInitializationError: Field 'name' has not been initialized.`

### `late` fields with an initializer — [FLAVOR-DART-LATE-MEMBERS]

`late final int n = load();` in a class calls `load` at the first read of `n`, once, and never when nothing reads it or a write comes first (#962). The initializer may read other fields and call methods. One that throws leaves the field empty, so the next read runs it again. The field works through a superclass, a mixin and `?.`, and a list, set or map in it can be written in place.

The field lowers to a getter, a setter and a final field that holds an object of a small class made for it: the value, which may be missing, and for a type that takes `null` a `bool` that says whether there is one. The class of the field therefore needs no mutable store, which an abstract class can't have. An initializer that calls nothing and reads nothing runs when the object is made, because nobody can tell. A field whose type is neither written nor clear from its initializer (a text or a new object of a class without type parameters) is refused, and so is one whose type names a type parameter of its class. Tested under GC and ARC in `dart_flavor/late_members.rs`.

### Code that Dart runs item by item — [FLAVOR-DART-LAZY-CODE]

An `Iterable` is an Osprey list, built where the call stands. Dart runs the function of a `map`, `where`, `expand`, `takeWhile`, `skipWhile` or `Iterable.generate`, and the body of a `sync*`, only when an item is asked for (#963). Both give the same when that code only computes and nothing that it reads changes before the last item was asked for ([FLAVOR-DART-LAZY-READS]). When it prints, writes outside itself, throws or never ends, directly or through what it calls, the call is refused with an error that names it, unless something asks for every item right there: `toList`, `toSet`, `join`, `forEach`, `fold`, `reduce`, `List.of` and the like, a spread, or a `for`-`in` whose body does nothing of the kind and never leaves early. Two such functions in one chain take turns in Dart, so they are refused too.

A method is judged by its name, over every class that has one of that name. Not seen: a failing `!`, cast or index in the function, and a function that comes in as a parameter. Tested under GC and ARC in `dart_flavor/lazy_code.rs`.

### What lazy code reads — [FLAVOR-DART-LAZY-READS]

Lazy code reads its variables, fields and collections when it runs, not where it is written:

```dart
var n = 0;
final g = [3, 1, 2].map((e) => e + n);
n = 10;
print(g.toList()); // Dart: [13, 11, 12]
```

Osprey has run the function by then, with the old `n`. So a change to anything that lazy code still reads is refused, until nothing can ask it for an item any more. This holds for a local, a field, a top-level or static variable, and a collection in any of them. It holds for the functions in the list above and the body of a `sync*`, with its parameters, and for all that they call: project functions and methods, local functions, and functions handed on to them as arguments or kept in a field. A loop over a lazy collection asks for an item each turn, so its body can't make such a change and go on. `.toList()` right behind the lazy call reads everything there, and what comes after may change it.

A field is judged by its name: a change to `n` of one object is refused while lazy code may read `n` of another. The variable of a `for` with `i++` is a new one each turn, as in Dart, so stepping it is no change. A function that can't be followed may read anything that some function of the project reads: one taken out of a collection, the answer of a call, or one in a field of an object that can't be told. A change to any of that is refused while lazy code may still call it. Such a function may also change whatever a function does that the project uses as a value, so calling one is refused while lazy code reads any of that. Tested under GC and ARC in `dart_flavor/lazy_reads.rs`.

### Operators and texts are calls — [FLAVOR-DART-OPERATOR-CALLS]

An operator is a method of the object on its left, and a text asks each object in it for its `toString()`. So the program calls its own code where it writes no call:

```dart
final g = [3].map((e) => v == w); // reads whatever `operator ==` reads
v.n = 10;
print(g.toList());
```

Every rule about calls holds for these too: what lazy code runs and reads ([FLAVOR-DART-LAZY-CODE], [FLAVOR-DART-LAZY-READS]), what changes a collection that another name or a loop still reads ([FLAVOR-DART-COLLECTION-ALIASES], [FLAVOR-DART-CHANGED-WHILE-LOOPING]), and the order things run in ([FLAVOR-DART-IMPERATIVE]). They are:

- `==`, `!=` (which calls `==`), `<`, `<=`, `>`, `>=`, the other operators a class can declare, `[]`, `[]=` and both for `v[i] += x`. A comparison with `null` calls nothing.
- `toString`, for each object in `'$v'`, and for what `print`, `join` and a `StringBuffer` are given. A collection asks each of its items.
- `==` and `hashCode`, for the library's members that look for a value (`contains`, `indexOf`, `remove`, `toSet` and the like), for the items of a set and for the keys of a map. `compareTo`, for `sort()`.

`implied_calls.rs` lists them, for every check. The type of the object decides which method runs. A number, a text or a class without the method runs none, and an object that can't be told may run any method of that name. When a text asks each of its values is in [FLAVOR-DART-TEXT-ORDER]. Tested under GC and ARC in `dart_flavor/operator_calls.rs`.

### When a text asks its values — [FLAVOR-DART-TEXT-ORDER]

Dart's own sources disagree on when `'$v $n'` calls `v.toString()`:

- The [language specification](https://github.com/dart-lang/language/blob/main/specification/dartLangSpec.tex), under "String Interpolation", works each expression out into a string, in the order they occur: `v.toString()` runs before `n` is read.
- The [library of Dart's VM](https://github.com/dart-lang/sdk/blob/main/sdk/lib/_internal/vm/lib/string_patch.dart), in `_interpolate`, is given all the values and then asks each: `n` is read first.

Osprey works out every value first, as the VM does. It refuses a text in which a `toString()` changes what a later value reads, since the two print different texts there:

```dart
int n = 1;
class V { String toString() { n = 2; return 'v'; } }
print('${V()} $n'); // "v 2" by the specification, "v 1" in the VM: refused
```

A text whose values are of no known class is not refused: showing an object of such a type fails when it runs, so its `toString()` never does. A later value that only names a collection or an object is no such read: by both, its text shows what is in it by then. The other way around, a later value that changes what an earlier one shows is not refused, and Osprey follows the VM: `'$xs ${xs.removeLast()}'` shows what the removal left ([FLAVOR-DART-COLLECTION-WRITES]), where the specification shows the list as it was. The same holds for the order in which a `toString()` and a later value print. Tested under GC and ARC in `dart_flavor/text_order.rs`, from the text of the two sources: no Dart was run.

### Assignments and early exits in branches — [FLAVOR-DART-IMPERATIVE]

A Dart local lowers to a binding that is never changed, so an assignment makes a new binding of the same name. A branch, loop or `try` body that assigns a local declared outside it, or leaves early with `return`, `break` or `continue`, evaluates to an outcome record: each such local's last value, how the code left and what it returned. The code after it takes the locals from that record. A loop is a function that calls itself with them.

Only a write to the outer local counts. A local that a block, `catch` clause, `switch` pattern or loop header declares hides an outer one of the same name in its own block only, so the outer one keeps its value there and the other branches still write it (#897). A block that declares a variable of its own, as `{ final k = 5; xs.add(k); }`, hands on every other write inside it, whatever kind of write it is and whatever loop, branch or `try` stands around it (#919).

An assignment inside an expression, such as `xs[i++] = 9`, `print(n = 3)` or `while ((line = read()) != null)`, counts like one that is a statement: branches, loops and `try` bodies carry it out, and a loop's test and updates assign on every turn. The new binding is made ahead of the statement, in the order Dart evaluates: a read to the left of the assignment sees the old value (`xs[i] = i++` writes the old index) and one to the right sees the new. The right side of `&&`, `||` or `??`, either side of `?:` and an arm of a `switch` expression assign only when they run. Operands run from left to right around an assignment too: `f(--a, --a)` passes two different values, and `box.n + box.bump()` reads `n` first. A compound write reads its target before it runs its right side, so `box.n -= box.bump()` takes what `bump` answers from the old `n` (#923), and `x ??= v` runs `v` and writes `x`, through its setter if it has one, only while `x` is null. An element under a collection `if` or `for` assigns once for each time Dart runs it, and so does what follows a `?.` whose receiver is there. An assignment in a `switch` expression with a guard is refused.

The arguments of a call run in the order the call writes them, named ones too, whatever order the function lists its parameters in: `f(b: next(), a: next())` gives `b` the first answer. An override may list its named parameters in another order than the method it overrides.

### In-place collection writes — [FLAVOR-DART-COLLECTION-WRITES]

A Dart `List`, `Set` or `Map` is an Osprey value, so a write in place builds the collection as it is after the write and puts it back where it was: `xs.insert(0, e)` is `xs = [e, ...xs]`, and `m[k] = v` updates a copy and rebinds `m`. The place can be a local, a top-level variable, a static or instance field, or an element of any of them: `shelf.rows[0].add(1)`, `(m[k] ??= []).add(v)` and `m.putIfAbsent(k, () => []).add(v)` all write what `shelf` or `m` holds. Its indexes and calls run once, in the order they are written: `rows[i++].cells.add(v)` adds one to `i`, and `m[key()]?.add(v)` calls `key` once whether or not the key is there. `rows.last.add(v)` and `rows.first[0] = v` write `rows`, unless `first` or `last` is a field the class declares. `rows?.last.add(v)` and `m[k]?.removeLast()` write only when there is a collection, and answer `null` when there is none. A top-level variable written this way anywhere in the program becomes a static cell ([FLAVOR-DART-STATIC-CELLS]), so a write inside a function is seen by every later read. A loop carries each local written this way out of every iteration, as it carries an assigned one.

Every in-place method of the three types is a write: `add`, `addAll`, `insert`, `insertAll`, `remove`, `removeAt`, `removeLast`, `removeRange`, `removeWhere`, `retainWhere`, `retainAll`, `removeAll`, `replaceRange`, `setAll`, `setRange`, `fillRange`, `sort`, `clear`, `putIfAbsent`, `update`, `updateAll`, `addEntries`, `[]=`, `first=` and `last=`. One used as an expression answers what Dart's does, such as whether `Set.add` changed the set. A cascade writes its target: `final s = xs.toList()..sort()` binds the sorted copy (#901). A write to a collection no name or field holds, such as `f()[0] = 1`, changes nothing the program can read.

An argument that calls other code runs before the collection is read, so what that code writes to the same collection is kept: `log.add(noted(3))` ends with both elements when `noted` adds one itself. This also holds for `xs[i] = f()`, `xs[i] += f()` and `m[k] = f()` (#898). Building an object counts as a call when its class has a constructor body, a factory, or an initializer that calls something. A collection is one object wherever a statement names it, so what changes `xs` runs before `xs` is read: `print('$xs ${xs.removeLast()}')` shows what the removal left. [Dart List](https://api.dart.dev/dart-core/List-class.html)

### Collections with two names — [FLAVOR-DART-COLLECTION-ALIASES]

In Dart, `final b = a; b.add(1);` changes `a` as well. Osprey's collections are values, so the write would change `b` alone, and the program would go on with a wrong `a`. The compiler refuses such a write, and says to use one name or to change a copy, such as `[...a]` (#901).

To know which names share a collection, the frontend follows every function of the project in the order it runs. At each point it knows which collections each local, field and collection may hold, along each way through an `if`, a loop or a `try`. A call does what the function it runs does, whichever file that is in; a method call does what any class's version of the method may do.

Refused, each at the place that makes the change:

- A change through one name, field or item when something else that may still be read holds the same collection: `final b = a; b.add(1); print(a);`, `final row = rows[0]; row.add(1); print(rows);`.
- A change to an item that is in its collection twice, such as `[row, row]` or `List.filled(2, row)`.
- A call that changes a collection it is given, unless the caller does not read that collection again or gives it the answer (`a = grown(a)`). This includes what a constructor or a method changes later through a field that keeps it.
- Two fields that share a collection when the program changes one of them in place.
- A change to a collection that a lazy one (`map`, `where`, `keys`, `values`, `reversed`, a `sync*` and the like) still reads, also in its function or body ([FLAVOR-DART-LAZY-READS]).
- A function literal that other code may run at any time and that changes a collection some other name still reads.
- A function that changes its parameter, used as a value, and a local function called where a name it uses means another variable.
- A condition, a `switch` value, the items of a `for`, or the body of a `try` that calls a function to change a collection which the code after it reads: `if (put(a, 2)) print(a);`. The same holds for the elements of `[if (…) …]` and `[for (…) …]`. What the code after it gives a new collection first is not read: `if (put(a, 2)) { a = [7]; print(a); }` is allowed.
- A write to a place of a list, after a value whose function changes that list: `a[0] = pop(a)`. The place may be past the end by then, where Dart throws.
- An operand that changes a collection an earlier operand of the same expression holds: `[a, grow(a, 2)]`, `one(a, pop(a))`, `'$a ${grow(a, 2)}'`.

Allowed, because nothing could miss the change: a new collection, a name nothing reads again, `var b = a; b.add(1); print(b);` with `a` not read later, a collection a function made and answers, and `rows.add(row); row = [];`.

The operands of an expression run from the left: the receiver and the arguments of a call, both sides of an operator, the items of a literal, the parts of a text. Where a later one changes a collection that an earlier one only names, as in `one(a, a.removeLast())`, the name is read once they have all run, so it shows the change as Dart's does. This holds for a name that never gets another collection. A method that changes its receiver, as `a.add(a.removeLast())`, reads it after its arguments. What an earlier operand answered, or keeps, cannot be read again, so a change to that is refused. Each of these printed the collection as it was before the change.

The compiler does not run the program, so it also refuses some that are right. It takes both ways through an `if` as possible: after `if (c) b = a;`, changing `b` counts as changing `a`. It does not tell the items of a collection apart by their index, so after swapping two rows a change to one is refused if the other is read, and so is `two(rows[0], grow(rows[1], 1))`. It knows which names get another collection by their spelling alone, so `'$a ${next()}'`, where `next` changes `a`, is refused when a variable called `a` is assigned anywhere in the program. A function that fills a map it is given, such as a memo table passed as a parameter, is refused when the caller goes on to read the map, as the caller would not see what was put there. Calling it again is no such read when all it does is `return kept[key] ??= value;` with a `value` that `key` alone decides: each call finds the answer or works out the same one. The key must be an `int`, a `bool`, a `String` or an enum, because equal `double` keys can be two values: `1 / 0.0` is not `1 / -0.0`.

A field whose type does not say what it holds (`dynamic`, `Object`, a type parameter, or none) is followed by its name, so a collection read through one counts as any that a field of that name may hold. A function of which the compiler knows nothing may answer, or keep, any collection it is given.

One case is still wrong without an error. A loop that puts a new collection in a list each time, as `rows.add(row); row = [];` does, leaves many items that nothing else holds and perhaps one that a local still does. A change to one of them, such as `rows[0].add(1)`, is let through, although Dart would show it in `row` too when that item is the last one. It is let through only when the loop made something that the local may hold. A local that holds any other item of the list still counts, so `var l = g[0];`, a loop of `g.add([6])` and then `g[0].add(1)` are refused when `l` is read later (#969).

### Constant and unmodifiable collections — [FLAVOR-DART-CONSTANT-COLLECTIONS]

In Dart, changing a constant collection, or one that `List.unmodifiable`, `Set.unmodifiable` or `Map.unmodifiable` made, throws `Unsupported operation`. Osprey's collections are values, so the change would go through. The compiler refuses it instead, by the same reasoning about what each name may hold (#969):

- A collection literal is constant after `const`, in the value of a `const` variable or static field, in the arguments of a `const` constructor, and as the default of a parameter. So is every literal inside it.
- `unmodifiable` makes a collection whose items may still change.
- A call is refused when the function it runs changes such a collection that it is given, or that a parameter starts as.
- Where a name may hold a constant collection or another one, a change is refused.

A copy may change: `[...c]`, `c.toList()`, `List.of(c)`. So may a new collection under the same name.

### Lists with a fixed length — [FLAVOR-DART-FIXED-LENGTH]

In Dart, `List.filled` makes a list with a fixed length: adding an item or removing one throws `Unsupported operation`. The compiler refuses that, by the same reasoning as for a constant collection.

- `List.filled` makes one unless it says `growable: true`. `List.generate`, `List.of` and `List.from` make one where they say `growable: false`. Where `growable` is not written as `true` or `false`, the list may have a fixed length.
- `add`, `addAll`, `insert`, `insertAll`, `remove`, `removeAt`, `removeLast`, `removeRange`, `removeWhere`, `retainWhere`, `replaceRange`, `clear` and `length =` are refused, also where a function that is given the list does it.
- The items may change: `[]=`, `first =`, `last =`, `sort`, `shuffle`, `fillRange`, `setAll` and `setRange`.
- A copy may grow: `[...c]`, `c.toList()`, `List.of(c)`.

### Changing what a loop goes over — [FLAVOR-DART-CHANGED-WHILE-LOOPING]

In Dart, a `for`-`in` loop and the methods that go over a collection, such as `forEach`, throw `Concurrent modification` when they go on after their collection got another length. Osprey's loop goes over the collection as it was, so the change would go through. The compiler refuses the change instead, in the loop itself and in a function it calls.

- A `for` in a list, set or map literal, `[for (final x in c) f(x)]`, is held to the same rule, with an `if` or a spread in it or not. It goes over the items as they were, so another item is refused there too.
- `any`, `every`, `firstWhere`, `lastWhere`, `singleWhere`, `fold`, `reduce`, `removeWhere`, `retainWhere` and `updateAll` are loops too: Dart's library compares the length after each call of the function.
- `map`, `where`, `expand`, `takeWhile`, `skipWhile` and their like call their function when somebody reads their items, and reading them is the loop that throws. A function given to them that changes the length of what they go over is refused where it stands, read or not.
- `indexWhere` and `sort` don't throw in Dart. `indexWhere` goes on with the changed list, and `sort` keeps what its comparison changes. Osprey runs both on the list as it was, so the change is refused: another length in `indexWhere`, any change to the list in `sort`.
- Another item in place of one, as in `c[2] = 5` or `c.sort()`, is no error in Dart: it reads each item when the loop comes to it. A `for`-`in` statement over a local list that never becomes another list does the same here, for what is changed under the name in its header. Any other loop, and every method above, goes over the items as they were, so the change is refused there, as it is over a field, a view such as `c.reversed` or the values of a map.
- A list under two names is one list, and the loop reads it until it ends. After `final d = c;`, a loop over `c` refuses `d.add(1)` and `d[2] = 5`, whether anything reads `c` later or not. A function that loops over one parameter and changes another refuses a call that gives it one list for both: `go(c, c)`.
- An item the loop has already read may change: `c[i] = …` in `for (final (i, x) in c.indexed)`, and `m[k] = …` for the loop's own key. A loop over `m.keys` reads no values, so any may change. `removeWhere` and `retainWhere` keep the items they had, so there not even their own may change.
- A function given by its name, as in `c.any(by)`, is held to the same as one written there. What it answers is not followed, so a change before its `return true` is refused too.
- A change after which the loop does not go on is no error: `if (x == 2) { c.remove(x); break; }`. Neither is one before the `return true` that ends an `any`, a `firstWhere`, an `indexWhere` or a `lastWhere`, or the `return false` that ends an `every` or a `takeWhile`. Any other answer than those literals counts as going on. `orElse` runs after the loop.
- `for (final x in c.where(…))`, `m.keys`, `m.entries`, `m.values` and other views go over what they are made of. `c.toList()` and `[...c]` are copies.
- `m[k] = v` is refused in a loop over `m`, since it may add a key, unless `k` is the key the loop got from `m`.
- A change that may leave the length as it was is refused too, such as adding an item and removing another, or `remove` of an item that is not there.
- A function given to other code, or kept in a field, a list or a parameter, counts as run wherever something is called that can't be followed: `f.go()`, whose body calls a field, may run each function that this code gave away. An assignment gives a function away as an argument does: to a field, a setter, a `late` or a nullable one with `??=`, in a cascade, or into a list or a map. This holds for a closure, a local function, a method taken as a value and a top-level function, which may change a top-level list. When the loop is in a function that is called, or that function only goes on reading what it was given, the call is refused that gives it both the collection and what holds the function. Tested in `dart_flavor/kept_calls.rs` and `dart_flavor/assigned_functions.rs`.

### Sets — [FLAVOR-DART-SETS]

A `Set` keeps its elements without repeats, in the order they were added, as Dart's does. Whether an element is there, for `contains`, `add`, `remove` and `indexOf` alike, is asked with Dart's `==`: values, enums, and objects whose class overrides `==`. A class that does not is refused there, because its `==` asks whether two objects are the same one ([#811](https://github.com/Nimblesite/osprey/issues/811)).

### Map keys — [FLAVOR-DART-MAP-KEYS]

An Osprey `Map` stores its keys as strings, so a Dart key is stored as the text that tells it apart from every other key of its type (`1`, `true`, `Suit.clubs`), and `keys`, `entries` and `forEach` give back the key it was. A key with no such text, an object or a collection, is refused: two of them would share one entry (#901). Numbers that are equal are one key, as in Dart: `1.0` finds what `1` was given, and `-0.0` what `0.0` was. A map gives back `0.0` for a key that was first added as `-0.0`, where Dart gives back `-0.0`. A number and the text that spells it are two keys: `{'1': 'text', 1: 'number'}` has two entries. In a map whose key type is `Object` or `dynamic`, a whole `double` such as `1.0`, an enum value, an object and a collection raise `UnimplementedError` where the program does not say the type of the key: `1.0` is the key `1` there, and would be shown as `1`. A map is walked, and printed, in the order its keys were first added: a new value leaves a key in its place, and a key that is removed and added again comes last ([#784](https://github.com/Nimblesite/osprey/issues/784)).

### Order without a comparator — [FLAVOR-DART-ORDER]

`xs.sort()` orders numbers, strings and objects of a class that implements `Comparable` by their `compareTo`, as Dart does. A list of anything else needs a comparator. The sort is stable.

### Abort effects and `throw` — [FLAVOR-DART-THROW]

Nothing in Osprey throws or panics ([`Result`](0004-TypeSystem.md#resultt-e--err-result)). Dart `throw value` lowers only to a `control abort -> never` operation of a declared, row-tracked effect — never an untyped exception or hidden `any` catch-all. `try`/`catch` handles only a declared abort effect, and never another effect's abort; arithmetic faults are handled only by `attempt(() => e)` (`Result<T, ArithFault>`, [ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked)). `finally` uses the [shared totality rules](0017-AlgebraicEffects.md#finalization-effects-finalization). A `try` with no `finally` that ends its function, and whose body and every `catch` return or throw, is the function's value: its handler is the outermost expression, so a catch-all `catch` discharges `DartThrow` from the function's row and an Osprey caller needs no handler (#747).

An `on C` clause catches by class. The exception's class tag decides ([FLAVOR-DART-RUNTIME-TAG](#runtime-tags-on-plain-classes--flavor-dart-runtime-tag)), so another class with the same fields passes on to the next clause, and `on Exception` or `on Error` takes every class of the program that implements or extends it. An error `dart:core` or Flutter declares carries its class too, so `on StateError` catches one and `on Error` or `on ArgumentError` catches those below it (#890). A mutable object is a handle that names no class, so the `throw` says which class it is. `extends Error` means what `implements Error` does.

A thrown object reaches the handler as an `any`, which knows its fields and not its `toString`. The `throw` therefore sends the text along: in a `catch (e)`, `'$e'`, `print(e)` and `e.toString()` answer that text, and so does the report of an exception nothing catches. `rethrow` and `throw e` pass on what was first thrown. The text is made when the object is thrown, so a plain `catch` does not show a change made to the object afterwards; a clause that names the class does. The text of an object stops the program where nothing says its class: one a `catch` hands to another function as an `Object`, and one a function was given as an `Object` and throws ([FLAVOR-DART-SHOW](#showing-values--flavor-dart-show)). `ArgumentError.value`, `ArgumentError.notNull`, `RangeError.value`, `RangeError.range` and `RangeError.index` build the message Dart's do, and `RangeError.checkNotNegative`, `checkValidRange` and `checkValidIndex` throw it. An entry in another flavor that handles `DartThrow` reads the text with `dart_core::Errors::shown(e)` and the object with `dart_core::Errors::unwrapped(e)`.

A `throw` leaves a `try` with every write made before it, and so does a `return`, `break` or `continue`. While the `try` runs, each local or parameter its body writes (or a clause, when there is a `finally`) therefore lives in an effect cell around the `try` alone; its last value is an ordinary local again after it. Inside a loop, the `try` is a function of its own, so a loop of any length runs in one frame. `finally` reads what the body and the clauses wrote and keeps what it writes itself. A `finally` that returns, breaks or continues decides how the `try` is left, as in Dart: a pending `return` or `break` is dropped, and so is a thrown value. A closure made inside the `try` holds the value a local has where the closure is made, as one that only reads a local does elsewhere.

This covers a local of any type a test can or cannot narrow. The type is the written one, or the one the initializer has: a literal, an operator, a member or method of a known type, a constructor, or a call, whose generic result takes its type from the arguments. A local whose type names a type parameter of its own function, that holds functions (a function, or a `List` or `Map` of them), or whose type the frontend cannot tell from the initializer stays a plain binding, which a `throw` takes back to its value from before the `try` (#896). A `try` is therefore refused when it can throw after such a write and a clause, a `finally` or the code behind it reads the local. "Can throw" means a `throw`, a `!`, an `as`, an index into a list, a division by something other than a literal, or a call of the program's own code.

What Dart throws itself is an object of its class in a `catch`: `xs[9]` is a `RangeError`, `xs.first` of an empty list a `StateError`, `n!` and a failed `as` a `TypeError`, `int.parse('x')` a `FormatException`, a failed `assert` an `AssertionError`, and `double.infinity.toInt()` an `UnsupportedError`. An `on` clause and `is` find it as they find one the program throws. The text of a `RangeError` for an index does not name the index, as Dart's does. An entry in another flavor that handles `DartThrow` is given the text alone, and `dart_core::Faults::caught(e)` is the object. A division by zero is no `throw`: it is an arithmetic fault ([ARITH-CHECKED](0037-ArithmeticEffects.md#try--arith-checked)).

### Checked assertions — [FLAVOR-DART-ASSERT]

`assert(condition[, message]);` evaluates its Boolean condition once; on `false` it evaluates the optional message and performs a declared `control abort -> never` assertion effect visible in the function's row.

### Nominal runtime identity — [FLAVOR-DART-RUNTIME-TYPE]

The Dart frontend records the concrete class name in every vtable family. `runtimeType` reads that name when the value's static type is known and no concrete class of its family declares type parameters; otherwise the name would drop type arguments Dart shows, so the frontend rejects `runtimeType` there. `is` checks the class and its declared supertypes, including fully specified generic supertypes. The frontend substitutes type arguments through superclass, mixin, and interface declarations and checks the resulting arguments covariantly. `is!` negates the check. The tested expression is evaluated once. Runtime tests that need a general generic witness or an erased `Object` or `dynamic` representation remain open.

A test of an `Object` or `dynamic` value for a collection is covariant, as in Dart: `is List<num>` takes a `List<int>`, a `List<double>` and a `List<num>`, `is List<int?>` takes a `List<int>`, and `is List<Shape>` takes a list of any member of the family `Shape` heads. `List` and `List<dynamic>` take every list, and `Map` and `Map<dynamic, dynamic>` every map.

A test is refused, never answered `true`, when the value does not hold its answer:

- a list of a member of a family (`List<Square>`), because the list is held at the root
- `List<Object>`, because the family arm would also take a `List<int?>`
- a list of `double`, at any depth, because a `List<num>` holds `double`s too and is no `List<double>`
- every `Set`, because a set is held as a list
- every map with type arguments other than `dynamic` and `Object?`, because a map does not say its key type: an empty `Map<int, int>` would be a `Map<String, int>`. Test `is Map` and read the values: `m['a']` works on an `Object`

A `Set` still passes `is List`, where Dart answers `false`.

### `if`-`case` statements — [FLAVOR-DART-IF-CASE]

`if (value case pattern when guard) then else otherwise` desugars before lowering to `switch (value) { case pattern: if (guard) then else otherwise; default: otherwise }`. `value` evaluates once, and `pattern`'s bindings are in scope in `guard` and `then`. A pattern that matches every value, a plain binding or `_`, gets no `default` arm. Patterns follow `switch` statements' rules. A branch with a `break` or `continue` for an enclosing loop stays unsupported, since inside the `switch` it would leave the `switch` instead.

### Indexed iteration — [FLAVOR-DART-FOR-INDEXED]

`for (final (i, x) in xs.indexed)` and its typed form `for (final (int i, T x) in xs.indexed)` walk `xs` by index, as a plain `for`-`in` over `xs` does, and bind `i` to the current index before the body. `xs` evaluates once. Other record patterns in a `for`-`in` head, and `indexed` in a collection `for`, remain open.

### Named records — [FLAVOR-DART-RECORDS]

A `typedef` whose target is a record type, such as `typedef Named = ({String path, bool caseSensitive});` or `typedef Mixed = (int, {String label});`, lowers to an Osprey record type with one field per record field. A positional field is named by its slot, as in a positional record literal. A record literal with labelled fields, such as `(path: '/', caseSensitive: false)`, lowers to an Osprey record. Dart records are structural, so when exactly one non-generic record typedef in the project has exactly the literal's field names, the literal constructs that type; otherwise it stays an anonymous record, which Osprey accepts only where the expected record type is annotated. Generic record typedefs, record types written outside a `typedef`, `$1`-style positional field access and record patterns with labelled fields remain open.

### Dependency tree-shaking — [FLAVOR-DART-REACHABILITY]

A project's root packages are the packages no other package imports through a `package:` URI, together with any file outside a package. Every declaration of a root package is lowered. A top-level function, class or extension member of any other package is lowered only when a lowered declaration names it, directly or through a chain of such declarations; the functions lowering itself calls, such as the `equals` matcher `expect` wraps a plain expected value in, always count as named. Names are matched conservatively: every identifier in a declaration counts, so a declaration that might be reached is kept. An unsupported construct in a dependency declaration that nothing reaches therefore does not fail the program, while the same construct in a reached declaration still does. Enums, typedefs, top-level variables and directives are always kept.

### Runtime tags on plain classes — [FLAVOR-DART-RUNTIME-TAG]

A plain Dart class lowers to an Osprey record, and records are structural: an `Object` value, erased to `any`, carries its field names but not its class. So the frontend gives a hidden `__dart#typeName` string field to every plain record class that an `is`, `as` or `on` test anywhere in the project names, directly or through a supertype it extends or implements. Every constructor sets the field to the class name.

`e is C` and `e is! C`, where `e` is statically `Object`, `Object?` or `dynamic`, match the open row `{ __dart#typeName, .. }` and compare the tag with each tagged class that is a `C`. A record of the same shape without the tag, such as an untested class with the same fields, never passes the test. `null` and scalar values fail it. When the test names exactly one tagged class and every field of that class is a non-nullable `String`, `int`, `double` or `bool`, an `if` or `?:` whose condition tests a local promotes that local to `C` in the branch the test guards: the frontend matches the class's exact row, checks the tag and reads each field back through a checked scalar arm, so `e is C ? e.message : …` reads the real field. The program is closed, so when `C` names an abstract class or mixin that no concrete class extends, implements or mixes in, `e is C` is `false` (and `e is! C` is `true`) for every `e`; `e` is still evaluated. A test that would need any other field and `as C` from an erased source remain open.

### Equality — [FLAVOR-DART-EQUALITY]

`a == b` runs `a` once, then `b` once. `null` equals only `null`. What two present values compare depends on their static types:

| Types | `==` |
| --- | --- |
| Numbers, texts, booleans, enum cases | The values. An `int` equals the `double` of the same value |
| A class that declares `operator ==`, or has one above it | A call of that operator |
| One side `Object` or `dynamic`, the other a number, text, boolean or enum | `true` when the held value has that type and is equal |

`!=` negates `==`. A class of a family compares with any member of the family, by the operator of the class the left side is when the program runs, and `super == other` calls the one above. Inside the operator, `other is C` tests the class `other` is, and promotes it.

An object has no identity in Osprey: a class without a mutable field is a plain record. So `identical(this, other)` as the first test of an `operator ==`, which only saves time, is left out, and what asks for identity elsewhere is refused. It answered `false`, also for one object compared with itself.

- `==` of a class that has no `operator ==`. Declare one, or compare a field.
- `==` of two lists, sets or maps. Compare their elements.
- `==` of two values both held as `Object`. Give one its type.
- `identical` of anything but `int`, `bool`, enum cases and `null`.

`contains`, `indexOf` and `remove` of a list compare its elements the same way. Open: `==` on a class with type parameters, which is refused. [Dart equality](https://dart.dev/effective-dart/design#equality)

### Checked vtable casts — [FLAVOR-DART-CHECKED-CAST]

`as` can check a known non-nullable source and target that share a vtable family and have closed, layout-compatible representations. The frontend uses the nominal tag and covariant subtype relation when the source type alone does not guarantee the cast. Success returns the original receiver. Error performs a declared `control abort -> never` type-cast effect naming the actual and expected types. The source evaluates once. A declared nullable field followed by `!` supplies its present type to the cast and preserves the field payload's representation. Casts across distinct layouts or from an erased source remain open. Only the source's view of the family root must be closed: `this as Animation<double>` inside a generic subclass of `Animation<double>` needs no check, while a view that depends on an open type parameter remains open. A cast that always fails stands for any member access on its result, so `(this as Animation<double>).value` throws before the read. A subclass's own fields read through the shared record as [FLAVOR-DART-MEMBER-SLOTS] describes.

A raw generic target such as `x as Animation` accepts every instantiation of that family and preserves the receiver's runtime type. A closed cast such as `x as Animation<double>` still checks its type argument.

### Subclass fields through a vtable family — [FLAVOR-DART-MEMBER-SLOTS]

Every member of a vtable family is the family's one record, which holds the root's fields and one closure per method. A field `f` that a non-generic member `C` declares beyond the root gets a slot `__dart#C#f` in that record. The slot is `f`'s type made nullable, or `f`'s own type when `f` is already nullable. Every constructor fills the slots of each class it is a subtype of, including inherited ones, and sets the rest to `null`. `x.f` reads the slot when `x`'s static type is a class that declares or inherits `f`. The static type guarantees the slot is filled, so the read is the field's value. `if (x is C)` and `x is C ? a : b` narrow a local `x` of a family type to `C` in the guarded branch, and so does `if (x is! C) return …;` for the statements after it. The value is unchanged, since every member is the same record, and `x as C` checks as [FLAVOR-DART-CHECKED-CAST] describes. A field that some member's methods assign lives in that member's cell store ([FLAVOR-DART-CELLS]) and gets no slot, and a generic member's fields get none either. A non-generic method or getter that a member declares beyond the root, and that no superclass declares, gets a slot holding its closure over the constructed object. That closure runs the constructed class's own override. `x.m(…)` calls it and `x.g` reads it, with the same static-type rule. Setters, operators, a member's own generic methods (the base's are [FLAVOR-DART-GENERIC-VTABLE-METHODS]) and calls with named arguments remain open. Record field types name each non-generic family member as its family root, since the member's own name is an alias of the root's record.

### Generic vtable specialization — [FLAVOR-DART-GENERIC-VTABLES]

Inherited fields and method signatures substitute type arguments along each superclass edge. The vtable constructor, subclass alias, and captured method receiver retain the class type parameters and resulting root arguments. Direct constructor calls can supply the arguments explicitly or infer them from typed values, and redirecting factories forward explicit arguments. A method's own type parameters shadow class parameters when its signature is substituted. Runtime tests use the concrete class's declared type arguments when available ([FLAVOR-DART-RUNTIME-TYPE]).

Inside a vtable method specialized for a concrete class, `this is Base<T>` and `this is! Base<T>` can be decided from the receiver's declared supertype when both its projected type and the tested type have closed arguments. The frontend uses the same covariant subtype check as nominal runtime tests. Checks that depend on an unresolved type parameter require a runtime witness.

For a generic vtable constructor called with closed type arguments, the frontend computes the receiver's matching result for each closed target type tested by its inherited methods. The generated constructor stores those Boolean witnesses alongside the method receiver's fields. Explicit type arguments or a matching declared constructor type supply the arguments. A named redirecting factory substitutes its class arguments into the unnamed target constructor and forwards its witnesses. Calls to that factory evaluate user arguments in source order before mapping them to parameters. General open generic calls, Dart SDK types outside the project index, and casts that require an unresolved receiver layout remain open.

### Generic base methods — [FLAVOR-DART-GENERIC-VTABLE-METHODS]

A generic method the family's base declares (`U drive<U>(Animatable<U> child)`) cannot be one record field, since a field has one type. It gets one slot per type-argument tuple its call sites fix: written explicitly (`drive<double>(…)`), or inferred by matching each argument's static type against its parameter (`Doubler`, an `Animatable<double>`, against `Animatable<U>` fixes `U` to `double`). The frontend lowers the project once to collect them, then lowers it again for output. Every constructor fills each slot with its class's closure at those arguments, a call goes through the slot for its tuple, and the call's static type is the return type at them. A call whose arguments leave a type argument open (only a lambda's body would fix it), or one at a type parameter of the enclosing declaration, is rejected with that reason: write the type arguments, or call at a closed type. Inside a family method copy, a self-call's explicit type arguments follow the copy's class type parameters (`this.drive<double>(…)` in `Box<T>` instantiates `Box_drive<T, double>`).

## Types — [FLAVOR-DART-TYPES]

| Dart | Osprey |
| --- | --- |
| `int` | `int` |
| `double`, `num` | `float` |
| `String` | `string` |
| `bool` | `bool` |
| `void` | `Unit` |
| `Object`, `dynamic` | `any` |
| `List<T>` | `List<T>` |
| `Map<K, V>` | `Map<K, V>` |
| `Result<T, E>` | `Result<T, E>` |
| `R Function(A, B)` | flat function type `(A, B) -> R` |
| `typedef Name<T> = Target;` | manifest `Stmt::Type` alias |

## Classes, enums and algebraic types — [FLAVOR-DART-CLASSES]

Dart's immutable data modeling maps directly onto Osprey's closed records, algebraic sum types, and modules:

- **`enum Name { a, b, c }`** lowers to a `Stmt::Type` sum type with unit variants `Name_a`, `Name_b`, `Name_c`. Member access `Name.a` lowers to `Name_a`, and `case Name.a:` in `switch` lowers to `Pattern::Constructor`.
- **`sealed class Base` with subclasses `class Sub extends Base`** in the same file lowers to a single `Stmt::Type` sum type `Base` whose variants are each subclass with its instance fields. `switch` on `Base` checks exhaustiveness through Osprey's HM checker.
- **[FLAVOR-DART-SUBCLASS]** A non-sealed `abstract class Base` is open to subclasses anywhere, so its concrete subclasses form a vtable family, whether they are declared in its file or another one. The family record carries each instance field and one closure per instance method. Every concrete subclass's constructor fills the closures with its own overrides, so a call dispatches by receiver, and `super.m(…)` reaches the superclass's member.
- **Plain `class Name` with instance `final` fields** lowers to a `Stmt::Type` closed record.
- **Static-only `class Icons` / `class Colors`** (only `static` fields and methods, no constructors or instance fields) lowers to a `Stmt::Module`, so `Icons.add` and `Colors.blue` lower to `Icons::add` and `Colors::blue`.
- **Constructors**: `const Foo(...)` and `new Foo(...)` drop the `const`/`new` modifier. Positional `this.field` constructor parameters map to record field names; optional named parameters with default values fill in omitted defaults at call sites. Named/factory constructors (`EdgeInsets.all(...)`) lower to `ClassName_ctorName(...)` functions.
- **Instance methods**: lower to functions taking `this: ClassName` as first parameter (enabling Osprey UFCS `obj.method(args)`), with bare instance field names resolved to `this.field`. A bare `field = value` inside a method writes the field; it never declares a local that shadows it.
- **[FLAVOR-DART-METHODS]** An instance member (method, getter, setter or `operator ==`) of a plain class, one that is outside every vtable family, mutable store, sealed hierarchy and `State`, lowers to the function `Class_member`. Two classes may then declare the same member in one library or in two imported libraries. `x.m(…)`, `x.g`, `x.s = v` and `x == y` call the member of the class that declares it in `x`'s static class chain. When that class is unknown, the call uses the only plain class that declares the member, if exactly one does. Inside the class, `m(…)`, `this.m(…)` and a bare getter `g` reach its own member. A class name declared by two libraries keeps its bare member names, because the project index cannot tell the two classes apart.
- **[FLAVOR-DART-INHERIT-CONCRETE]** A subclass of a concrete class declared once in the project inherits that class's instance fields and methods when the class has no type parameters, superclass or constructor beyond `C();`, and every instance field starts from its own initializer (Flutter's `ChangeNotifier` is the model; `class Base { int _v = 0; void put(int x) { _v = x; } }` too, #706). The frontend desugars this before lowering: each base field and method the subclass does not redeclare is copied into the subclass, base fields first, which then lowers with its own `Sub_method` and sees every field it holds. A class applying a mixin with no `on` constraint, whose methods all have bodies and whose fields all have initializers, takes the mixin's fields and methods the same way (#707), with Dart's precedence: its own members, then the last mixin applied back to the first, then the superclass; `x is M` still holds. A subclass kept in a `State` handler ([FLAVOR-DART-STATE]) is left as it was. A class with mutable fields that inherits only methods this way keeps them in a mutable store like any other mutable class, and its constructor call passes its named arguments, defaults filled in, in the constructor's parameter order.
- **[FLAVOR-DART-FIELD-ROWS]** A function-typed instance field lowers with a closed effect row ([EFFECTS-FIELD-ROWS](0017-AlgebraicEffects.md)), so a call through the field is trusted wherever the value travels. This covers a field whose type is a function type, a nullable function type (`void Function()?`) or a typedef without type parameters that names one (`VoidCallback`). In a project whose lowering introduces no runtime effect the row is empty, `![]`, and the call is provably pure. In a project that does (a `State` or `ChangeNotifier` handler, a mutable store, a vtable cell store, or `throw`), every row lists those effects and `Arith`, so a stored callback may call `setState` or write a store. The `X_Widget` effect of a `State` ([FLAVOR-DART-STATE]) is never in a row: a stored callback that reads `widget` is rejected. The private runtime effects and entry runners (`*_Store_run`, `*_Cell_run`, `*_scope`) a row or handler names are exported from their library so other libraries and the entry's `main` can name and handle them. The row is left off when a parameter of the field's function type is itself a function, or a type parameter of the class that a construction may instantiate with a function (flutter_test's `Matcher<T Function()>` for `throwsA`). Osprey writes no row on a parameter's function type, so a stored function that calls that parameter could never be proven to fit the row.
- **[FLAVOR-DART-FORWARDING-FACTORY]** A named factory whose body is one call of a constructor of its own class, each argument a parameter or a literal (`factory Button.tonal({..}) => Button._(onPressed, label, true)`), is inlined at each call site rather than lowered to a function. The record is built where the caller writes the callback, so the callback is checked against the field's row ([FLAVOR-DART-FIELD-ROWS]) just as a `this.` parameter is. A call-site argument other than a literal, a name or a function literal is bound first, in call order. A generic class keeps the function form.
- **[FLAVOR-DART-ARITH]** Dart integer `+ - *` desugar to `wrapAdd`/`wrapSub`/`wrapMul` and double `/` to `floatDiv`, so they match Dart and never abort. `%` and `~/` keep `Arith` and need `attempt(() => …)`. An int literal where Dart expects a `double` is a double: in a comparison or arithmetic with a double, written to a `double` variable (`c = 20`, `c ??= 3`, `c = b ? 1 : 2`), returned by a function, local function or closure that answers one, given to a parameter that takes one, held in a `List<double>` or a `Map<K, double>`, or the value of a `double` constant or static field. The `1` of `d ?? 1` with a `double? d` is what its place wants: a double where a `double` is wanted or nothing says what is (`final x = d ?? 1`, `'${d ?? 1}'`), and the `int` it is where an `Object?` may stand (`print(d ?? 1)`). It is refused where a `num` is wanted, because a `num` here holds only doubles. A `num` constant, and a `num` variable or static field that nothing writes again, is the `int` it was given: `const num k = 3` prints `3`. A `num` local is also the `double` it starts as. An argument of a closure held in a `final h = (double z) => z` or in a field must be written `5.0`. A double's `floor()`, `ceil()`, `round()` (half away from zero), `truncate()` and `toInt()` answer an `int`, throwing Dart's `UnsupportedError` for NaN or an infinity; the `*ToDouble()` forms answer a `double`; `int.toDouble()` widens; and `~/` on doubles truncates the quotient to an `int`.
- **[FLAVOR-DART-EXTENSIONS]** `extension Name<T> on Type { … }` desugars to top-level functions: each instance method or getter `m` becomes `Name_m`, generic over the extension's type parameters then its own, whose first parameter `this` has the `on` type. A call `x.m(…)` or getter read `x.g` that no member of `x`'s declared class answers reaches `Name_m` when `x`'s declared type is the `on` type. With `x`'s type unknown, it does so when `Name_m` is the only extension member named `m` and no project class declares an instance member `m`. Osprey's uniform call syntax passes `x` as `this`, across libraries too. Static members, setters, operators and fields of an extension, extensions on function or nullable types, and extension types remain unsupported.
- **[FLAVOR-DART-MUTABLE-INDEX]** `field[k] op= v` (or `this.field[k] op= v`) inside a class writes into its own map or list field. The field is read once, updated at `k` with the same update a local index write uses, and written back, so the object holds the updated collection. Such a write makes a plain class a mutable store, as a field assignment does. A mutable-store class reads and writes through its accessors (also for `obj.field[k] = v` from outside), and a `State` class ([FLAVOR-DART-STATE]) through its state effect. The scan for field writes covers loop, `try`, `catch`, `finally` and `switch` bodies. Another holder of the same collection does not see the write, because Osprey collections are values.
- **[FLAVOR-DART-CELLS]** A concrete, non-generic class in a cross-file vtable family whose methods assign its own instance fields keeps those fields in a mutable store of their own, `C_Cells`. The family record holds the store's handle, and the constructor allocates it from the fields' initial values. Inside `C`'s methods a read or write of such a field goes through the store's accessors, so every vtable closure, each holding a copy of the record, sees the same field. Fields the methods never assign stay in the record, and fields the vtable base declares are not moved. Every mutable store's handler is imported into the program entry, the entry library's own included.
- **Visibility**: Dart's leading-underscore rule governs module exports — names starting with `_` are `Visibility::Private`, all other declarations are `Visibility::Exported`.

## Functions and bindings — [FLAVOR-DART-FUNCTIONS]

- Top-level functions (`void main() { ... }`, `Widget build(BuildContext context) => ...;`) lower to `Stmt::Function`.
- Arrow lambdas `(a, b) => expr` and block lambdas `(a) { ... }` lower to `Expr::Lambda`.
- `final`, `const`, `var`, and typed local declarations lower to `Stmt::Let`.
- Simple local rebinding (`x = v;`, `x += v;`, `x++;`, `x--;`) lowers to immutable shadowing `Stmt::Let`, matching [FLAVOR-TS-FUNCTIONS].

## Asynchronous spelling — [FLAVOR-DART-ASYNC]

Osprey has no futures, so Dart's asynchronous spelling is accepted and lowers to the synchronous program it denotes: every awaited call has already completed when it returns.

- An `async` modifier before a `{` or `=>` body of a function, method or lambda is dropped.
- `await e` lowers to `e`. `await` and `async` remain ordinary identifiers where they name a value (`await + 1`).
- `Future<T>` lowers to `T`.

This lets a ported test suite keep its `await` calls unchanged.

## Nullable types — [FLAVOR-DART-NULLABLE]

`T?` (including `void Function()?`) lowers to `Option<T>` (`Some { value }` / `None`):

- Plain `T` lifts to `Some`; omitted nullable named parameters default to `None` (`null`).
- `e ?? fallback` is `e`, and `fallback` does not run, where `e` is of a type that takes no `null`, as in `(s.width = 7) ?? 1`. The type argument of a generic call takes `null` when one of the arguments that tell it does.
- `e ?? fallback`, `e == null`/`e != null`, `e?.m…`, and `c ? x : null` operate on `Option<T>`; optional chains flatten into a single `Option<T>` layer, never `Option<Option<T>>`.
- `e!` ([FLAVOR-DART-NULL-CHECK]) performs a declared `control abort -> never` null-check effect visible in the function's row on `None`.
- A `T?` is never accepted where a plain `T` is expected; decode it first.
- A `dynamic` is an `any` and holds `null` as one value of its own, whatever `T?` it came from. `== null`, `!= null`, `??` and `??=` read it. A `dynamic` local, field or top-level variable with no written value starts as `null`.

## Stateful widgets and `setState` — [FLAVOR-DART-STATE]

Flutter's `State<W>` subclasses and `setState(VoidCallback)` lower onto Osprey algebraic effects with no mutable Dart heap objects:

- `class FooState extends State<W>` emits a closed record `FooState_Fields` (the instance fields), a framework effect `FooState_Effect` (`read`, `write`, `takeFresh`, `markDirty`, `isDirty`, `dispose`, `isDisposed`, `snapshot`, `restore`), an effect `FooState_Widget` (`get`), an initializer `FooState_init`, a dirty query `FooState_isDirty`, and two runners: `FooState_scope(work)` owns the cells in scoped `mut` locals and runs `work` under their handler, and `FooState_run(widget, work)` runs `work` with `widget` answering the state's `widget`.
- The cells outlive a `build`, as a Flutter `State` outlives its widget. The scope creates the fields from their initializers with `FooState_init`, so a read always has a value and never raises: a `State` needs no abort handler and builds for targets without continuations (`ios-sim`). `widget` is not stored: it lowers to `perform FooState_Widget.get()`, which `FooState_run` answers with the widget of the build it runs. `initState` runs once, on the first build. The Dart entry `main()` runs inside every `FooState_scope`, so a callback the widget tree carried away (`onPressed: _increment`) reads and writes the same state when the framework fires it between builds. A carried callback that reads `widget` outside `FooState_run` is rejected at compile time as an unhandled effect.
- A host whose entry returns between events ([MODULES-FILE-SCOPE-BINDING](0025-ModulesAndNamespaces.md)) keeps a `FooState_Snapshot` in a file-scope cell of its entry source: it starts from `FooState_empty()`, and handles each event inside `FooState_scope` with `FooState_restore(snapshot)` first and `FooState_snapshot()` last.
- A `ChangeNotifier` subclass whose constructor takes no arguments lowers the same way without a `widget`; nothing rebuilds it, so its `Foo_run(work)` is a scope of its own with fresh cells.
- One `State` class has one set of cells: two mounted widgets of the same `StatefulWidget` class share their state. Per-element state is not built yet.
- Instance methods of `State` lower without a `this` receiver parameter so `void _increment() { setState(() { ... }); }` has verbatim `VoidCallback` (`fn() -> Unit`) type.
- Field reads lower to `(perform FooState_Effect.read()).<field>`, field assignments (`=`, `+=`, `++`) lower to `read` + record update + `write`, and `setState(cb)` runs `cb()` then performs `markDirty()`.

Tested end to end under GC and ARC by `src/toolchain/crates/osprey-cli/tests/dart_flavor.rs` and `src/osprey/tests/flavors/dart/state_setstate.dart`.

## Control flow and pattern matching — [FLAVOR-DART-CONTROL]

- `if (cond) { ... } else { ... }` and `cond ? a : b` lower to `Expr::Match` on `bool`.
- Guard clauses (`if (bad) { return a; } return b;`) take the remaining statements as the `else` branch.
- `switch (x) { case Pattern: ... }` and Dart 3 `switch (x) { Variant(field: final v) => expr, _ => expr }` lower to `Expr::Match` with `Pattern::Constructor`, `Pattern::Literal`, `Pattern::Binding`, and `Pattern::Wildcard`.

## Modules and interoperability — [FLAVOR-DART-INTEROP]

- Leading `// osprey: namespace=<ns>` and `// osprey: module=<Mod>` directives use the shared `file_header::Directives`. `library name;` supplies the namespace when no directive is present.
- `import 'package:<pkg>/<file>.dart'` lowers to `Stmt::Import` targeting namespace `<pkg>` and module `<PascalCase(file)>`.
- Relative `import 'widgets.dart'` lowers to `Stmt::Import` in the current file's namespace.
- `show A, B` lowers to `ImportSelection::Members`; `as alias` sets `alias` with `ImportSelection::Whole`; plain imports lower to `ImportSelection::Wildcard`.
- `dart:*` core imports are ignored because Osprey's prelude supplies built-in primitives and collections.
