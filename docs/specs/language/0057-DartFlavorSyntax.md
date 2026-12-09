# Dart Flavor Syntax

**Status: implemented, with known gaps.** Some `dart:core` calls still return a fixed value instead of Dart's result (`identical`, `RegExp` matching, `String.fromCharCodes`, URI percent-encoding, `DateTime.now`); [#518](https://github.com/Nimblesite/osprey/issues/518) lists them. Concrete Dart 3 syntax surface over Osprey's canonical AST, with no Dart VM, targeting a foundational port of Flutter (`@osprey/flutter`) that runs a basic Flutter application natively on Osprey.

This specification adds a Dart surface to [Language Flavors](0023-LanguageFlavors.md), not a Dart runtime. Its first package port is `@osprey/flutter`, porting Flutter's foundational layers (`foundation`, `painting`, `rendering`, `widgets`, `material`) onto Osprey's immutable values, algebraic data types, Hindley–Milner type system and host-independent frame/event model (modeled on `@osprey/native`).

## One language, no Dart VM — [FLAVOR-DART-BOUNDARY]

The concrete syntax is Dart 3; the canonical AST is Osprey. The frontend parses Dart source in process, validates the supported surface, and lowers directly to `osprey_ast::Program`. Dart spelling disappears before project assembly, Hindley–Milner inference, effect checking, static specialization, memory management and LLVM generation. These phases must not inspect the source flavor ([FLAVOR-BOUNDARY]).

There is no Dart VM, isolate heap, garbage-collected object graph shared with Dart, `dart:async` event loop, `Future`/`Stream` runtime, Skia/Impeller C++ engine, or `pub` dependency in a compiled program. Existing Osprey types, arithmetic policies, closures, effects, handlers and memory backends (GC and ARC) retain their meaning. Osprey never panics, aborts or exits ([FAILURE-EXPLICIT]): every fallible operation returns `Result<T, E>` or performs a handled effect.

## Source selection — [FLAVOR-DART-SELECT]

The extension is **`.dart`**, the CLI spelling is `--flavor dart`, and the source marker is `// osprey: flavor=dart`. The shared selection precedence is unchanged: explicit override, leading flavor marker, extension, then Default. A marker/extension conflict is an error unless an explicit override resolves it.

Because `.dart` is a common extension, project discovery is opt-in ([FLAVOR-PYTHON-SELECT], [FLAVOR-TS-SELECT]). An optional `[project].dart_sources` list in `osprey.toml` names Dart-flavor files as literal paths relative to the manifest inside a declared source root. Only listed files and a `.dart` entry explicitly named by the manifest are discovered. Each file resolves its own flavor, so a project may combine `.osp`, `.ospml`, `.py`, `.ts` and `.dart` files together.

When the project has a local [Dart package configuration](https://github.com/dart-lang/language/blob/main/accepted/2.8/language-versioning/package-config-file-v2.md) at `.dart_tool/package_config.json`, selected files inside a configured package URI directory take their library identity from the package name and the path relative to that directory. Relative imports and `package:` imports and exports can then address those libraries across the selected source set. The configuration supplies identities and does not select further source files.

### Library re-exports — [FLAVOR-DART-REEXPORT]

An unqualified import of an unannotated Dart library under `lib/` sees public declarations re-exported within the same package. The frontend normalizes relative paths and carries `show` and `hide` filters through transitive re-exports. Cycles terminate and multiple paths contribute the union of their visible names. An unaliased import with `show` selects names from both the library's declarations and those re-exports. Conditional exports, alias imports of re-exports, and compiler-generated helpers for filtered class exports remain open.

### Library parts — [FLAVOR-DART-PARTS]

A selected library can declare other selected files in the same package with `part 'uri';`. Each file must identify its owner with `part of 'uri';` or with the owner's declared Dart library name. A part may belong to one library and uses the owner's imports and private declarations. The Dart frontend joins the selected sources in directive order and lowers one Osprey module. Dart frontend diagnostics retain the physical part filename and line. Later compiler diagnostics use the joined library's source positions.

## The dart:core module — [FLAVOR-DART-CORE]

Calls on Dart's core types (`String`, `Uri`, `List` and the other `dart:core` and `dart:async` names) lower to one Osprey module, `dart_core::Core`, compiled into every Dart batch. Each call returns what the Dart SDK returns for the same input: `Uri.resolve` merges paths and removes dot segments as [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986#section-5.2) does, and `List.generate` calls its generator for every index in order. The module is not the user's code, so the analyzer reports none of its lines. Tests check this module against `dart run` output. The calls that still return a fixed value are listed in [#518](https://github.com/Nimblesite/osprey/issues/518).

## Concrete syntax and parser — [FLAVOR-DART-CST]

The compiler parses Dart 3 in process with a hand-written lexer and recursive-descent parser in `src/toolchain/crates/osprey-syntax/src/dart/` (zero extra third-party crates). Recursive descent is bounded by the shared `MAX_SYNTAX_DEPTH` (512); deeper nesting returns `syntax nesting limit exceeded` at the offending position without recursing past the limit. Positions are 1-based lines and 0-based byte columns.

- Leading `///` and `/** ... */` comments attach as `DocComment` to the following declaration.
- Annotations (`@override`, `@immutable`, `@protected`, `@pragma(...)`) are accepted on declarations, members and parameters.
- Single-quoted, double-quoted, raw (`r'...'`), and triple-quoted strings are supported, including Dart interpolation (`'$ident'`, `'${expr}'`) lowered directly to `Expr::InterpolatedStr`.

### Ordering operators — [FLAVOR-DART-ORDERING]

Dart class declarations for `operator <`, `operator <=`, `operator >` and `operator >=` lower to ordinary instance methods. The frontend dispatches to the declared method when the left operand is a constructor call or a static field with a declared class type. Numeric comparisons use the existing binary expressions. Dispatch through locals, parameters and inherited declarations requires further Dart static type information.

### Integer bit masks — [FLAVOR-DART-BITWISE]

Integer `&`, `^`, `|` and unary `~` lower to Osprey's corresponding bitwise builtins. The parser applies `&` before `^` and `|` and binds unary complement before the binary operators. Boolean and class operator dispatch remain open.

### Integer shifts — [FLAVOR-DART-SHIFTS]

The Dart frontend lowers integer `<<`, `>>` and `>>>` to the existing word shifts. Adjacent angle tokens form a shift in expression position and retain their individual roles when closing nested type arguments. Shifts associate to the left and bind between addition and bitwise conjunction. The frontend evaluates each operand once, left to right, and raises a Dart error for a negative count. Counts of at least 64 use the saturated word result. Shift assignments and overloaded shifts remain open.

### Local declarator lists — [FLAVOR-DART-LOCAL-DECLARATORS]

A local declaration can introduce several comma-separated names, with or without an explicit type. Each declarator inherits the declared type and lowers in source order, so later initializers can read earlier values. Each nullable declarator without an initializer starts as `null`; a non-nullable declarator without one follows the existing local assignment lowering.

### List spreads — [FLAVOR-DART-LIST-SPREAD]

List literals may mix ordinary elements and `...values` spreads of a `List<T>`. A `...?values` spread of a `List<T>?` contributes no elements when the value is `null`. The frontend lowers these forms to ordered list concatenation and preserves an explicit list element type.

### Conditional list elements — [FLAVOR-DART-LIST-CONDITIONALS]

A list literal may include `if (condition) element` with an optional `else element`. Conditions execute once in source order. Only the selected element contributes values, and a missing `else` contributes an empty list. Each branch can be an ordinary element, a spread, an iteration or another conditional element. Pattern conditions and conditional set elements remain open; map literals take the same elements ([FLAVOR-DART-MAP-ELEMENTS]).

### List iteration elements — [FLAVOR-DART-LIST-FOR-IN]

A list literal may include `for (final value in values) element`, or use a typed declaration or `var` for the loop variable. The list-backed iterable evaluates once before the binding enters scope. Each item contributes its element in iteration order. A conditional body can omit items, a spread can contribute several, and iteration elements can nest. C-style headers, assignment into existing variables, general Dart `Iterable` values, and set iteration elements remain open.

### Map literal elements — [FLAVOR-DART-MAP-ELEMENTS]

A map literal may mix `key: value` entries with `...map` and `...?map` spreads, `if`/`else` elements and both forms of iteration element, nested as in a list. Each entry contributes a one-entry map and each spread its map, collected in source order through the list forms above, then merged left to right, so a later entry for a key replaces an earlier one. A `...?map` of a `null` map contributes nothing. `length`, `isEmpty` and `isNotEmpty` of a `Map` read its size. Null-aware entries (`?key: value`) remain open. Tested under GC and ARC by `dart_list_iteration_preserves_order_and_lexical_scope`.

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

### Chained assignment statements — [FLAVOR-DART-CHAINED-ASSIGN]

The statement `a = b = v;` stores `v` in `b`, then in `a`. When `b` reads back without side effects (a variable, or a field of one), the frontend desugars it to the block `{ b = v; a = b; }`, whose assignments reach the code after it as Dart's do. An assignment a statement evaluates first, such as the receiver of `(cache ??= make()).length` or the whole value of `return last = next;`, is hoisted into a statement before the rest, which reads the target back (`target!` after `??=`, which Dart types as non-null). Its target must read back without side effects: a variable, a field of one, or an index of one by a variable. Other assignments used as values remain unsupported.

### Indexed cascade reads — [FLAVOR-DART-INDEX-CASCADE]

A cascade section may start with an index or follow a member with another selector, such as `rows..[row][column]`. Its postfix selectors use ordinary Dart expression lowering on the captured receiver. Where the list and its element type are known, the frontend unwraps the bounds-checked lookup, preserves the element's type, and raises a Dart error on an invalid index. Reading a cascade section discards the selected value and preserves the original receiver.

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

A non-generic class without a superclass can use a named generative constructor whose initializing formals assign every stored field. Supported bodyless constructors lower to the existing Osprey constructor expression, with simple scalar defaults and omitted nullable arguments. Supplied argument expressions evaluate once in source order, including when written out of field order. An integer literal can initialize a declared double field. The built-in `double.infinity` and `double.negativeInfinity` lower to their floating-point constants. Dart constant interning remains open.

### Redirecting factories — [FLAVOR-DART-FACTORY-REDIRECT]

A named factory can forward positional and named arguments to a supported constructor in the same or another library. Both `factory` and `const factory` use the same forwarding path. The frontend checks argument shape and emits a typed function whose result uses the existing class representation. Optional arguments inherit scalar literal or implicit null defaults from the target. A public argument label can initialize a private field through the target's `this._field` formal. Compile-time constant identity, nonliteral defaults, import-prefixed targets, redirect chains, and unnamed factories remain open. [Dart redirecting factories](https://dart.dev/language/constructors#redirecting-factory-constructors) · [Dart private named parameters](https://dart.dev/language/constructors#private-named-parameters)

### Unnamed constructor tear-offs — [FLAVOR-DART-CONSTRUCTOR-TEAR-OFF]

`Class.new` produces a callable that constructs a value only when invoked. This lowering supports explicit unnamed constructors whose parameters are required positional field formals on a non-generic class without a superclass, as well as the field initializer constructors described in [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]. Other constructor signatures still produce diagnostics. [Dart constructor tear-offs](https://dart.dev/language/constructors#constructor-tear-offs)

### Generic function instantiation — [FLAVOR-DART-INSTANTIATION]

`f<T>` written as a value, without a call, instantiates a top-level generic function: `identity<E>` passed as an argument or bound to a local is the function `f` itself, and type inference supplies the type argument where the value is used, so the explicit arguments add no check. A generic type literal, such as `List<int>` or a class name with type arguments used as a value, still fails compilation as unsupported. [Dart generic function instantiation](https://dart.dev/language/generics#using-generic-methods)

### Constructor field initializers — [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]

An unnamed generative constructor on a concrete non-generic class can combine positional parameters and field formals with a list of field assignments. Direct calls accept optional positional parameters with scalar literal defaults or implicit null defaults for nullable parameters. Tear-offs require positional parameters without defaults. The frontend lowers the initializer expressions in the declaring library and evaluates them in source order before allocating the instance. Direct constructor calls and tear-offs share this lowering. It also supports vtable subclasses whose ancestors have no instance fields, mixins, or constructor work. Constructor bodies, initializer assertions, and declaration defaults combined with initializer lists remain open. [Dart initializer lists](https://dart.dev/language/constructors#use-an-initializer-list)

### Exceptions — [FLAVOR-DART-THROW]

Dart exceptions are an algebraic effect. A program has exactly one throw effect, `dart_core::Errors::DartThrow`, with `control raise: fn(any) -> Unit`. Every library of a batch raises through it, so a `catch` in any library sees what any other library threw. The payload is erased ([TYPE-ANY](0004-TypeSystem.md#the-any-type--type-any)) because Dart throws any object. `throw value`, a failed null check `e!` and `rethrow` all perform `raise`, which no handler resumes, so a throw stands in for any type. The batch declares `dart_core` once, and the Dart entry's `main` handles the effect by printing `Unhandled exception:` and the value, then ending.

- **`try`/`catch`:** `try { B } catch (e) { C }` is a dynamic handler of `DartThrow` around `B`. Its arm binds `e` to the thrown value and runs `C` in place of the rest of `B`. `on Object` and `on dynamic` catch everything, as `catch` does.
- **`finally`:** `finally { F }` adds an outer handler whose arm runs `F` and throws the value on. `F` also runs after the joined outcome on every other way out: falling through, `return`, `break` and `continue`.
- **Joins:** `B`, each `catch` body and `F` are joined regions ([FLAVOR-DART-IMPERATIVE]), so locals they assign reach the code after the `try`, and `return`, `break` and `continue` inside them leave exactly as in Dart.
- **`rethrow`:** throws again the value the innermost enclosing `catch` bound.
- **Not supported yet:** an `on T` clause that tests the thrown type, several `catch` clauses, and a `catch` that reads its stack trace each fail compilation as unsupported, pending [FLAVOR-DART-RUNTIME-TYPE].
- **Known ARC leak:** under ARC, throwing again from an arm (`finally`, `rethrow`) leaks the payload until [issue 470](https://github.com/Nimblesite/osprey/issues/470) is fixed. `dart_flavor/exceptions.rs` stays red under ARC until then.

### Checked assertion statements — [FLAVOR-DART-ASSERT]

`assert(condition[, message]);` evaluates its Boolean condition once. Success continues without evaluating the message. Failure evaluates the optional message once and raises the non-resuming `DartError` effect with a failed-assertion diagnostic. This lowering runs assertions in Dart-flavor programs. Release-mode elision, constructor initializer assertions, and Dart's catchable `AssertionError` object remain unsupported. [Dart assertions](https://dart.dev/language/error-handling#assert)

### Nominal runtime identity — [FLAVOR-DART-RUNTIME-TYPE]

The Dart frontend records the concrete class name in every vtable family. `runtimeType` reads that name when the value's static type is known and no concrete class of its family declares type parameters; otherwise the name would drop type arguments Dart shows, so the frontend rejects `runtimeType` there. `is` checks the class and its declared supertypes, including fully specified generic supertypes. The frontend substitutes type arguments through superclass, mixin, and interface declarations and checks the resulting arguments covariantly. `is!` negates the check. The tested expression is evaluated once. Runtime tests that need a general generic witness or an erased `Object` or `dynamic` representation remain open.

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

`e is C` and `e is! C`, where `e` is statically `Object`, `Object?`, `dynamic` or a `catch` binder, match the open row `{ __dart#typeName, .. }` and compare the tag with each tagged class that is a `C`. A record of the same shape without the tag, such as an untested class with the same fields, never passes the test. `null` and scalar values fail it. A thrown value is erased, so `catch (e) { e is C }` tests what was thrown. When the test names exactly one tagged class and every field of that class is a non-nullable `String`, `int`, `double` or `bool`, an `if` or `?:` whose condition tests a local promotes that local to `C` in the branch the test guards: the frontend matches the class's exact row, checks the tag and reads each field back through a checked scalar arm, so `e is C ? e.message : …` reads the real field. The program is closed, so when `C` names an abstract class or mixin that no concrete class extends, implements or mixes in, `e is C` is `false` (and `e is! C` is `true`) for every `e`; `e` is still evaluated. A test that would need any other field, `as C` from an erased source, and `on C` clauses remain open.

### Equality overrides — [FLAVOR-DART-EQUALITY]

A non-generic class outside a vtable family can override `operator ==(Object other)`. When both operands of `a == b` or `a != b` have that class as their static type, the frontend calls the override, and `!=` negates the result. Inside the override, `other` has the class as its type: `other is C` and `other is! C` are decided statically, and `other.field` reads the class's own fields. Any other operand type keeps Osprey's equality rules, which reject records, so `Object` is never compared through an erased `any`. A `State` or `ChangeNotifier` subclass keeps its fields in its effect handler, so no `==` dispatch reaches its override, and the frontend does not lower that override; comparing two such objects with `==` remains a compile error. Equality across a subclass, on a vtable family or generic class, or with an operand typed `Object`, `dynamic` or nullable remains open.

### Checked vtable casts — [FLAVOR-DART-CHECKED-CAST]

`as` can check a known non-nullable source and target that share a vtable family and have closed, layout-compatible representations. The frontend uses the nominal tag and covariant subtype relation when the source type alone does not guarantee the cast. Success returns the original receiver. Failure raises a Dart type-cast error naming the actual and expected types. The source evaluates once. A declared nullable field followed by `!` supplies its present type to the cast and preserves the field payload's representation. Casts across distinct layouts or from an erased source remain open. A subclass's own fields read through the shared record as [FLAVOR-DART-MEMBER-SLOTS] describes.

### Subclass fields through a vtable family — [FLAVOR-DART-MEMBER-SLOTS]

Every member of a vtable family is the family's one record, which holds the root's fields and one closure per method. A field `f` that a non-generic member `C` declares beyond the root gets a slot `__dart#C#f` in that record. The slot is `f`'s type made nullable, or `f`'s own type when `f` is already nullable. Every constructor fills the slots of each class it is a subtype of, including inherited ones, and sets the rest to `null`. `x.f` reads the slot when `x`'s static type is a class that declares or inherits `f`. The static type guarantees the slot is filled, so the read is the field's value. `if (x is C)` and `x is C ? a : b` narrow a local `x` of a family type to `C` in the guarded branch, and so does `if (x is! C) return …;` for the statements after it. The value is unchanged, since every member is the same record, and `x as C` checks as [FLAVOR-DART-CHECKED-CAST] describes. A field that some member's methods assign lives in that member's cell store ([FLAVOR-DART-CELLS]) and gets no slot, and a generic member's fields get none either. A non-generic method or getter that a member declares beyond the root, and that no superclass declares, gets a slot holding its closure over the constructed object. That closure runs the constructed class's own override. `x.m(…)` calls it and `x.g` reads it, with the same static-type rule. Setters, operators, generic methods and calls with named arguments remain open. Record field types name each non-generic family member as its family root, since the member's own name is an alias of the root's record.

### Generic vtable specialization — [FLAVOR-DART-GENERIC-VTABLES]

Inherited fields and method signatures substitute type arguments along each superclass edge. The vtable constructor, subclass alias, and captured method receiver retain the class type parameters and resulting root arguments. Direct constructor calls can supply the arguments explicitly or infer them from typed values, and redirecting factories forward explicit arguments. A method's own type parameters shadow class parameters when its signature is substituted. Runtime tests use the concrete class's declared type arguments when available ([FLAVOR-DART-RUNTIME-TYPE]).

Inside a vtable method specialized for a concrete class, `this is Base<T>` and `this is! Base<T>` can be decided from the receiver's declared supertype when both its projected type and the tested type have closed arguments. The frontend uses the same covariant subtype check as nominal runtime tests. Checks that depend on an unresolved type parameter require a runtime witness.

For a generic vtable constructor called with closed type arguments, the frontend computes the receiver's matching result for each closed target type tested by its inherited methods. The generated constructor stores those Boolean witnesses alongside the method receiver's fields. Explicit type arguments or a matching declared constructor type supply the arguments. A named redirecting factory substitutes its class arguments into the unnamed target constructor and forwards its witnesses. Calls to that factory evaluate user arguments in source order before mapping them to parameters. General open generic calls, Dart SDK types outside the project index, and casts that require an unresolved receiver layout remain open.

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
- **[FLAVOR-DART-INHERIT-CONCRETE]** A subclass of a concrete class declared once in the project inherits that class's instance methods when the class has no instance fields, type parameters or superclass of its own (Flutter's `ChangeNotifier` is the model). The frontend desugars this before lowering: each base method the subclass does not override is copied into the subclass, which then lowers with its own `Sub_method` and sees its own fields. A subclass kept in a `State` handler ([FLAVOR-DART-STATE]) is left as it was. A class with mutable fields that inherits only methods this way keeps them in a mutable store like any other mutable class, and its constructor call passes its named arguments, defaults filled in, in the constructor's parameter order.
- **[FLAVOR-DART-FIELD-ROWS]** A function-typed instance field lowers with a closed effect row ([EFFECTS-FIELD-ROWS](0017-AlgebraicEffects.md)), so a call through the field is trusted wherever the value travels. This covers a field whose type is a function type, a nullable function type (`void Function()?`) or a typedef without type parameters that names one (`VoidCallback`). In a project whose lowering introduces no runtime effect the row is empty, `![]`, and the call is provably pure. In a project that does (a `State` or `ChangeNotifier` handler, a mutable store, a vtable cell store, or `throw`), every row lists those effects and `Arith`, so a stored callback may call `setState` or write a store. The `X_Widget` effect of a `State` ([FLAVOR-DART-STATE]) is never in a row: a stored callback that reads `widget` is rejected. The private runtime effects and `X_scope` runners a row names are exported from their library so other libraries can name and handle them. The row is left off when a parameter of the field's function type is itself a function, or a type parameter of the class that a construction may instantiate with a function (flutter_test's `Matcher<T Function()>` for `throwsA`). Osprey writes no row on a parameter's function type, so a stored function that calls that parameter could never be proven to fit the row.
- **[FLAVOR-DART-ARITH]** The Dart entry `main` handles `Arith` with Dart's answers: integer `+ - *` wrap to 64-bit two's complement and double division gives the IEEE result. Integer `%` by zero throws in Dart, so `Arith.remainderByZero` stays unhandled and such a program is rejected. When the project's field rows are populated ([FLAVOR-DART-FIELD-ROWS]) a row admits the whole of `Arith`, so there the entry, wherever it is declared (top level, namespace or module), throws `IntegerDivisionByZeroException` as Dart does.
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

This lets ported `flutter_test` suites keep Flutter's `testWidgets('…', (WidgetTester tester) async { await tester.pumpWidget(…); })` text ([FLAVOR-DART-FLUTTER-TEST]).

## Nullable types — [FLAVOR-DART-NULLABLE]

Flutter's public API passes `null` for an absent value, so `T?` lowers to Osprey's `Result<T, Unit>`:

- `T?` (also on function types, `void Function()?`) lowers to `Result<T, Unit>`; `null` is the `Error` case.
- A plain `T` is accepted wherever `T?` is expected, through the existing value-to-`Success` coercion.
- An omitted named constructor parameter whose declared or field type is nullable defaults to `null`.
- `e ?? fallback` is `e` when present, else `fallback`; `e == null` and `e != null` (either operand order) test presence.
- `e?.m…` evaluates the whole selector chain after `?.` on the present value and is `null` otherwise; a chain that is already `T?` (`a?.b?.c`, a nullable field) stays `T?`, never `T??`.
- `c ? x : null` (and `c ? null : x`) is `T?`: the non-`null` branch is lifted.
- `e!` ([FLAVOR-DART-NULL-CHECK]) is `e`'s value; on `null` it performs the `control` operation `DartError.raise` that no handler resumes, so nothing after it runs. The generated `main` handles it by printing Dart's `Unhandled exception:` report and ending the program. This is a desugaring in the Dart frontend only.
- An interpolated `T?` whose type the frontend knows (a declared `T?`, a function returning one, a `Map` index read) shows its value, or `null`, as Dart's `toString` does.
- A `T?` is never accepted where a plain `T` is expected; decode it first (`src/osprey/examples/failscompilation/dart_nullable_where_plain_expected.ospo`).

Tested end to end under GC and ARC by `src/toolchain/crates/osprey-cli/tests/dart_flavor.rs`.

## Stateful widgets and `setState` — [FLAVOR-DART-STATE]

Flutter's `State<W>` subclasses and `setState(VoidCallback)` lower onto Osprey algebraic effects with no mutable Dart heap objects:

- `class FooState extends State<W>` emits a closed record `FooState_Fields` (the instance fields), a framework effect `FooState_Effect` (`read`, `write`, `takeFresh`, `markDirty`, `isDirty`, `dispose`, `isDisposed`, `snapshot`, `restore`), an effect `FooState_Widget` (`get`), an initializer `FooState_init`, a dirty query `FooState_isDirty`, and two runners: `FooState_scope(work)` owns the cells in scoped `mut` locals and runs `work` under their handler, and `FooState_run(widget, work)` runs `work` with `widget` answering the state's `widget`.
- The cells outlive a `build`, as a Flutter `State` outlives its widget. The scope creates the fields from their initializers with `FooState_init`, so a read always has a value and never raises: a `State` needs no `DartThrow` handler and builds for targets without continuations (`ios-sim`). `widget` is not stored: it lowers to `perform FooState_Widget.get()`, which `FooState_run` answers with the widget of the build it runs. `initState` runs once, on the first build. The Dart entry `main()` runs inside every `FooState_scope`, so a callback the widget tree carried away (`onPressed: _increment`) reads and writes the same state when the framework fires it between builds. A carried callback that reads `widget` outside `FooState_run` is rejected at compile time as an unhandled effect.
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

## Foundational Flutter port — [FLAVOR-DART-FLUTTER]

Package `@osprey/flutter` (`src/osprey/packages/flutter/`) ports enough of Flutter's foundational layers in Dart-flavor Osprey to build, lay out, render, and interactively drive a basic Flutter application (e.g., the Flutter counter app), following `@osprey/native`'s host-independent immutable frame and control-ordinal dispatch model:

- **[FLAVOR-DART-FLUTTER-FOUNDATION]** `src/foundation.dart`: `Key` (`ValueKey`, `UniqueKey`, `NoKey`), `VoidCallback`, `ValueChanged<T>`, `DiagnosticLevel`, immutable state transitions.
- **[FLAVOR-DART-FLUTTER-PAINTING]** `src/painting.dart`: `Color` (`Color.fromARGB`, `Colors` palette), `Offset`, `Size`, `Rect`, `EdgeInsets` (`all`, `symmetric`, `only`, `zero`), `FontWeight`, `TextStyle`, `Alignment`, `MainAxisAlignment`, `CrossAxisAlignment`, `Axis`, `BoxConstraints` (`tight`, `loose`, `constrain`).
- **[FLAVOR-DART-FLUTTER-RENDERING]** `src/rendering.dart`: `DrawOp` canvas commands (`DrawRect`, `DrawCircle`, `DrawText` — `dart:ui` Canvas), `RenderNode` layout tree, `layoutWidget` box layout engine, `paintRenderTree` canvas painter and `mapDrawOps` host sink. `src/gestures.dart` holds `tapRenderTree`, which finds the widget under a pointer and fires its callback where the widget is matched ([FLAVOR-DART-FIELD-ROWS]). Hosts only render a GPU canvas (`ui::Drawing`) and forward raw `(x, y, down)` touches and viewport resizes — zero host widget mapping.
- **[FLAVOR-DART-FLUTTER-WIDGETS]** `src/widgets.dart`: `BuildContext`, `IconData`, `Icons`, `Widget` algebraic sum type (`Text`, `Icon`, `Center`, `Padding`, `SizedBox`, `Container`, `Column`, `Row`, `ElevatedButton`, `FloatingActionButton`, `AppBar`, `Scaffold`, `MaterialApp`, `Builder`), `FlutterApp<S>` / `runApp` session runner with control-ordinal tap dispatch (`Result`-checked, never panicking) and frame rebuilds.
- **[FLAVOR-DART-FLUTTER-MATERIAL]** `src/material.dart`: `ColorScheme`, `ThemeData` (`light`, `dark`), Material widget constructors and re-exports matching `package:flutter/material.dart`. `runApp(app)` draws one frame on `RootBinding`, a `ChangeNotifier` the host scopes with `RootBinding_scope`: it lays the app out on the surface the host set (`setSurface`), delivers the tap the host reported (`setPointer`) and paints; the host reads the frame with `frameOps()`. An app's `void main() { runApp(const MyApp()); }` is the standard Flutter entry and the host calls it once per event.

## Flutter testing library — [FLAVOR-DART-FLUTTER-TEST]

Package `@osprey/flutter_test` (`src/osprey/packages/flutter_test/`) ports Flutter's `flutter_test` widget testing framework to Dart-flavor Osprey, driven directly against `@osprey/flutter`'s `layoutWidget`, `paintRenderTree`, and `hitTestRenderTree`:

- **[FLAVOR-DART-FLUTTER-TEST-FINDERS]** `src/finders.dart`: `Finder` sum type and `find` constructors (`findText`, `findTextContaining`, `findByKind`, `findByTooltip`, `findByIcon`, `findDescendant`, `findAt`, `findFirst`, `findLast`) plus `findNodes(RenderNode, Finder) -> List<RenderNode>`.
- **[FLAVOR-DART-FLUTTER-TEST-MATCHERS]** `src/matchers.dart`: `WidgetMatcher` (`findsNothing`, `findsOneWidget`, `findsNWidgets`, `findsWidgets`, `findsAtLeastNWidgets`), `expectFinder` returning `Result<Unit, String>`, plus geometry/value assertion helpers (`expectInt`, `expectDouble`, `expectString`, `expectSize`, `expectOffset`).
- **[FLAVOR-DART-FLUTTER-TEST-TESTER]** `src/widget_tester.dart`: `WidgetTester<S, A>` supporting `pumpWidget`, `pump`, `tap(Finder)`, `tapAt(Offset)`, `setSurfaceSize(Size)`, `getSize(Finder)`, `getTopLeft(Finder)`, `getCenter(Finder)`, `getBottomRight(Finder)`, `paintOps()`, and `testWidgets` runner reporting pass/fail counts with zero panics ([FAILURE-EXPLICIT]).
- **[FLAVOR-DART-FLUTTER-TEST-WIDGETS]** Ported widget test suites under `src/osprey/packages/flutter_test/tests/` covering `Text`, `Padding`, `Center`, `SizedBox`, `Container`, `Column`, `Row`, `Icon`, `ElevatedButton`, `FloatingActionButton`, `AppBar`, `Scaffold`, and `MaterialApp`, running under both GC and ARC.
