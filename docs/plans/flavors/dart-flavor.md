# Dart flavor

**Open issues:** [#545](https://github.com/Nimblesite/osprey/issues/545) Dart overfits (OF-08) · [#518](https://github.com/Nimblesite/osprey/issues/518) `dart:core` shims return fixed values · [#29](https://github.com/Nimblesite/osprey/issues/29) `.dill` output target · [#687](https://github.com/Nimblesite/osprey/issues/687) Dart lowering synthetic warnings · [#692](https://github.com/Nimblesite/osprey/issues/692) Dart `///` doc `# Examples` parsing

Goal: add Dart 3 syntax as an Osprey language flavor (`--flavor dart`, `.dart`, `dart_sources`) lowering to the canonical `osprey_ast::Program`. The Flutter port and Flutter example apps built on this flavor live in [Nimblesite/osprey-flutter](https://github.com/Nimblesite/osprey-flutter).

Contracts: [spec 0057](../../specs/language/0057-DartFlavorSyntax.md) and [Language Flavors](../../specs/language/0023-LanguageFlavors.md).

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

## Dart static types and `Object`/`dynamic` [FLAVOR-DART-STATIC-TYPES]

Osprey has no universal type and the AST may not change, so the Dart frontend must know each expression's Dart static type, as Dart's own front end does.

- [ ] A Dart static-type pass over the CST: declared types of locals, fields, parameters and returns across the project index; literal and constructor types; method return types through the class hierarchy.
- [ ] `Object`/`dynamic` lower to one generated sum: `int`, `double`, `String`, `bool`, `null`, and an instance case carrying the root vtable with its `__asX` slots ([FLAVOR-DART-RUNTIME-TYPE]). The pass boxes a value where its static type flows into `Object`/`dynamic` and unboxes on `as`/`is`.
- [ ] `==` on `Object` dispatches to the class's `operator ==` slot, else identity, as Dart does.

## Dart docs and diagnostics [FLAVOR-DART-DOCS]

- [x] [#692](https://github.com/Nimblesite/osprey/issues/692): Dart `///` and `/** ... */` doc comments parse through `docparse::parse_doc` (sharing `strip_slash_doc_line`/`clean_block_doc` across flavors), and Dart `--doctests` snippets lower with the project's Dart `ProjectIndex` (`dart_doctests.rs`, `88aea6458`).
- [x] [#687](https://github.com/Nimblesite/osprey/issues/687): suppress remaining compiler-synthesized `redundant-annotation` warnings (`void main()` / `__dartMain`, `*_new`, `*_snapshot`/`*_restore`/`*_widget`/`*_empty`, vtable/listenable stub lambdas, untyped Dart lambdas receiving expected callback types, `this.field` named ctors, redirecting factories; `dart_synthetic_warnings.rs`).
- [x] [#678](https://github.com/Nimblesite/osprey/issues/678): support Dart `set prop(T v)` and `void set prop(T v)` property setter assignments in statement, expression and compound forms with strict Dart left-to-right evaluation order and clear `final`-field diagnostics (`dart_setter_assignments.rs` GC+ARC).
