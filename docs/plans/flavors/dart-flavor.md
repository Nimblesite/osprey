# Dart flavor

**Open issues:** [#545](https://github.com/Nimblesite/osprey/issues/545) Dart overfits (OF-08) · [#518](https://github.com/Nimblesite/osprey/issues/518) `dart:core` shims return fixed values · [#29](https://github.com/Nimblesite/osprey/issues/29) `.dill` output target · [#888](https://github.com/Nimblesite/osprey/issues/888) callbacks in fields of mutable classes · [#863](https://github.com/Nimblesite/osprey/issues/863) pattern declarations, `return field++` and interpolated `??=` · [#1005](https://github.com/Nimblesite/osprey/issues/1005) `\u` and `\x` escapes silently become text · [#896](https://github.com/Nimblesite/osprey/issues/896) a local assigned in a `try` keeps its old value after a throw · [#811](https://github.com/Nimblesite/osprey/issues/811) `identical()` is always false · [#791](https://github.com/Nimblesite/osprey/issues/791) a map with non-String keys cannot be iterated · [#915](https://github.com/Nimblesite/osprey/issues/915) a map with `Object` keys merges `1` and `'1'` · [#792](https://github.com/Nimblesite/osprey/issues/792) `super.m()` in an override is not defined · [#793](https://github.com/Nimblesite/osprey/issues/793) a named constructor of a subclass of an abstract base is never emitted · [#754](https://github.com/Nimblesite/osprey/issues/754) field assignment in an abstract class method is rejected · [#755](https://github.com/Nimblesite/osprey/issues/755) `this as Base<X>` in a generic abstract class fails · [#859](https://github.com/Nimblesite/osprey/issues/859) a local holding a sealed subclass loses its own fields · [#860](https://github.com/Nimblesite/osprey/issues/860) a mutable field in a subclass of a concrete class is lost · [#876](https://github.com/Nimblesite/osprey/issues/876) a case pattern does not narrow the matched variable · [#891](https://github.com/Nimblesite/osprey/issues/891) a method on an `InheritedWidget` subclass cannot be called · [#893](https://github.com/Nimblesite/osprey/issues/893) a redirect callback stored on a route cannot be called · [#663](https://github.com/Nimblesite/osprey/issues/663) `ModalRoute<Object?>?` as a return type fails in code generation · [#709](https://github.com/Nimblesite/osprey/issues/709) dot shorthands for constructors and static members · [#733](https://github.com/Nimblesite/osprey/issues/733) `List.asMap` is missing · [#842](https://github.com/Nimblesite/osprey/issues/842) a top-level `late` variable does not compile · [#871](https://github.com/Nimblesite/osprey/issues/871) `whereType`, `toString()` on a nullable and `toStringAsFixed` · [#907](https://github.com/Nimblesite/osprey/issues/907) a top-level `var` set by a capitalized function · [#911](https://github.com/Nimblesite/osprey/issues/911) `Enum.values`, `text * n` and the text of a record · [#889](https://github.com/Nimblesite/osprey/issues/889) `part` is refused outside `lib/` · [#862](https://github.com/Nimblesite/osprey/issues/862) an undefined name is reported as an unsupported feature · [#716](https://github.com/Nimblesite/osprey/issues/716) `--check` drops docs on static fields and exports private members · [#758](https://github.com/Nimblesite/osprey/issues/758) the 11 gaps in Flutter's own `dart:ui` · [#757](https://github.com/Nimblesite/osprey/issues/757) let a project supply `dart:ui` · [#910](https://github.com/Nimblesite/osprey/issues/910) `StringBuffer` copies its text at every write · [#912](https://github.com/Nimblesite/osprey/issues/912) `substring` and `length` read from the start · [#914](https://github.com/Nimblesite/osprey/issues/914) filling a `Set` is quadratic · [#504](https://github.com/Nimblesite/osprey/issues/504) Flutter example apps render wrong on the iOS Simulator

Goal: add Dart 3 syntax as an Osprey language flavor (`--flavor dart`, `.dart`, `dart_sources`) lowering to the canonical `osprey_ast::Program`. The Flutter port and Flutter example apps built on this flavor live in [Nimblesite/flosprey](https://github.com/Nimblesite/flosprey).

Contracts: [spec 0057](../../specs/language/0057-DartFlavorSyntax.md) and [Language Flavors](../../specs/language/0023-LanguageFlavors.md).

## Callbacks and assignments (2026-12-25)

- [ ] [#973](https://github.com/Nimblesite/osprey/issues/973): the check of `flosprey_test/tests` runs over 20 s on v0.52.1; `flosprey/tests` takes 2.7 s. Untried: merge equal stores in `put_all` and `stores`, which hold the same pair 8 to 30 times.
- [ ] 21 older tests say that their output comes from the Dart SDK, and nobody has shown a run. Run them with a real Dart and name its version, or change the words.
Each failed on 0.51.2 too. Ticked items are in v0.52.1.

- [x] A file with a closure-written local keeps its `// osprey: namespace=` header: the slot class it is given is not its first declaration (`e79fbd5b`, `dart_flavor/slot_headers.rs`).
- [x] [#888](https://github.com/Nimblesite/osprey/issues/888): `o.field(a)` calls the function a field of a mutable class holds ([FLAVOR-DART-FIELD-CALL], `dart_flavor/field_calls.rs`).
- [x] #888: `this.field(a)` inside the class, and with it every `this.field` read inside a mutable class, which read a field the handle does not have (`dart_flavor/field_calls.rs`).
- [x] #888: a function field named like a core method (`add`, `map`, `where`, `insert`, `clear`, `cancel`, `listen`, `complete`, `compareTo`, `toList`) is called as the field through `this`, bare and from outside (`dart_flavor/field_core_names.rs`).
- [x] `this.items.add(v)` and `this.items.clear()` on a `List` field of a mutable class write the class's store (`dart_flavor/field_core_names.rs`).
- [x] #888: a callback field with a named parameter, `box.scaled(3, times: 5)`, and a call of any other function value with named arguments ([FLAVOR-DART-FUNCTION-VALUES], `dart_flavor/named_arguments.rs`).
- [ ] #888: a call of a function value that leaves out an optional argument, `box.scaled(3)`: "This call passes 1 argument, but the function takes 2. Pass exactly 2." `DartType::Function` keeps no defaults, and only the callee knows them. Passing `3` to an `int?` parameter of a function value does not compile either.
- [ ] #888: a write from outside to a field of a generic class instance, `pair.last = 2` on `class Pair<T> { T last; … }`: "Class `Pair` has no setter or mutable field `last`. Declare `set last(...)` or a non-final field." A generic class is never a mutable-store class (`collect_mutable_classes`). The same write on a subclass instance (`sub.held = 3`, `sub.extra = 4`) works when the subclass declares a field of its own.
- [x] #888: a class that extends a mutable class with function fields, where the base's fields start from their initializers ([FLAVOR-DART-INHERIT-CONCRETE]): the inherited function field is called bare, through `this` and from outside (`dart_flavor/field_calls.rs`).
- [ ] #888: the same where the base's constructor takes a parameter (`class Sub extends Base { Sub(int scale) : super(scale); }`), with or without function fields: "The constructor `Sub` has no field `scale`. Remove `scale`: `Sub` takes no fields.", then "The record type `Sub` has no field `held`." [FLAVOR-DART-INHERIT-CONCRETE] leaves a base whose constructor takes or sets anything as it was, so the subclass gets none of its fields; it needs `super(...)` forwarding into a mutable store.

## Known differences from Dart (2026-12-25)

Found by comparing programs with the Dart SDK. #909 gives a wrong answer without an error.

- [ ] [#909](https://github.com/Nimblesite/osprey/issues/909): a set held as `Object` prints `[1, 2]`, and a whole `num` held as `Object` prints `3.0`. Elsewhere a whole `num` prints as Dart's or stops with an error. The third kind, `double`s below about `1e-314` that showed more digits, is fixed in every flavor.
- [ ] [#910](https://github.com/Nimblesite/osprey/issues/910): `StringBuffer` copies its text at every `write`, so its time grows with the square.
- [ ] [#914](https://github.com/Nimblesite/osprey/issues/914): a `Set` compares a new element with every one it holds, so its time grows with the square. Released 0.51.2 is fast because its `add` never looks for repeats.
- [x] [#915](https://github.com/Nimblesite/osprey/issues/915): `1` and `'1'` are two keys of a map with `Object` or `dynamic` keys ([FLAVOR-DART-MAP-KEYS]). `map_keys.rs` checks it.
- [ ] [#911](https://github.com/Nimblesite/osprey/issues/911): `Enum.values`, `text * n`, a list of nullable items and the text of a record do not compile, and the errors do not name what is missing.
- [ ] [#912](https://github.com/Nimblesite/osprey/issues/912): `substring` and `length` read a long text from its start each time, 2.3 times slower than 0.51.2 at 262,144 characters.

## Verbatim Dart public API: language blockers (2026-12-01)

Porting verbatim Dart libraries is blocked by the language, not the libraries. Probed against the compiler at a177224f5:

| Dart API needs | Osprey today | Evidence |
| --- | --- | --- |
| `setState`, `ChangeNotifier`, `State` fields: closures mutating captured state | Rejected: `state mutation is only allowed inside an effect handler arm` | `mut count` mutated in a returned closure |
| Nullable parameters (`Widget? child`, `VoidCallback? onPressed`, `onPressed: null` disables) | No `T?`/`null`: omitted field → `constructor requires field`; `== null` → type error | `class Button { final void Function()? onPressed; }` |
| `class MyApp extends StatelessWidget` in another file/package (open hierarchy, `build` override) | Subclasses lower to a sealed sum type only within one file | [FLAVOR-DART-CLASSES] |
| `context.watch<T>()`, `Provider.of<T>` (type-indexed lookup) | Osprey matches an `any` on its exact type ([TYPE-ANY-REIFIED]) and on a generic family ([TYPE-ANY-FAMILY]): on an `Object`, `is List`, `is Map` and `is Function` lower to family arms, and `is List<int>` or `is Map<String, int>` (a collection of scalars) to an exact arm that promotes the local (`dart_erased_collection_is`). A collection of a type that has subtypes (`is List<num>`, `is List<Widget>`) and type-indexed lookup are still open ([plan](../language/any-type-matching.md)) | spec 0004 |

The [error-model plan](../safety/error-model.md) owns Dart nullability and abort migration under [FLAVOR-DART-NULLABLE], [FLAVOR-DART-THROW], [FLAVOR-DART-NULL-CHECK] and [FLAVOR-DART-ASSERT].

## Runtime type tests [FLAVOR-DART-RUNTIME-TYPE]

The subclass encoding (record-of-closures vtables, [FLAVOR-DART-SUBCLASS]) loses the concrete type, and the AST may not change. Design, Dart frontend only:

- [ ] Each vtable base gets one slot per project subclass `X` (the index knows them all): `__asX: fn() -> X?`. A constructor fills its own and every ancestor's slot; the rest are `null`.
- [ ] `w is X` tests the slot's presence; `w as X` reads it, or raises Dart's `type 'A' is not a subtype of type 'X' in type cast` through the `DartError` path `e!` uses.
- [ ] `runtimeType` is a `__typeName` slot; a type literal (`Divider`) lowers to its class name.
- [ ] A generic method whose type parameter appears in `as T`/`is T` takes a hidden cast witness per such parameter; call sites pass it from the explicit type argument or the declared type of the binding.

Non-generic vtable instances now retain their concrete class name. The cross-library regression matches stock Dart on GC and ARC for `runtimeType`, superclass and interface membership, negation, and one evaluation of the operand. The checker rejects attempts to project that metadata from erased `Object` values. Cast slots, generic witnesses and dynamic boxing remain open.

Vtable constructors preserve concrete generic superclass arguments across intermediate generic classes ([FLAVOR-DART-GENERIC-VTABLES]). Under GC and ARC, the same `Source<num>` function distinguishes values declared with `Source<double>` and `Source<num>`, including their nested generic interfaces. Its outputs match stock Dart.

Generic concrete vtable aliases, constructors, and captured receivers now retain the class parameters. Explicit and inferred constructor arguments and a generic redirecting factory produced the same output as stock Dart on GC and ARC. The compiler rejected a string passed to an explicit `int` constructor. Runtime witnesses for those constructed arguments remain open.

A vtable base's generic method is held one slot per type-argument tuple its call sites fix, explicit or inferred from the arguments' static types ([FLAVOR-DART-GENERIC-VTABLE-METHODS], #755). `Fixed(21.0).drive(Doubler())` prints `42.0` and a sibling instantiation's `this as Animation<double>` throws Dart's cast error under GC and ARC; a call at an enclosing type parameter, or one whose type argument only a lambda's body fixes, is rejected with that reason. A generic subclass's cast to the closed instantiation it declares needs no runtime check, and a cast that always fails stands for the member access on it.

## Dart static types and `Object`/`dynamic` [FLAVOR-DART-STATIC-TYPES]

Osprey has no universal type and the AST may not change, so the Dart frontend must know each expression's Dart static type, as Dart's own front end does.

- [ ] A Dart static-type pass over the CST: declared types of locals, fields, parameters and returns across the project index; literal and constructor types; method return types through the class hierarchy.
- [ ] `Object`/`dynamic` lower to one generated sum: `int`, `double`, `String`, `bool`, `null`, and an instance case carrying the root vtable with its `__asX` slots ([FLAVOR-DART-RUNTIME-TYPE]). The pass boxes a value where its static type flows into `Object`/`dynamic` and unboxes on `as`/`is`.
- [ ] `==` on `Object` dispatches to the class's `operator ==` slot, else identity, as Dart does.
