# Matching on type over `any`

An arm over an erased `any` selects a value by its type
([TYPE-ANY-REIFIED](../specs/language/0004-TypeSystem.md#matching-on-type--type-any-reified))
or by its generic family
([TYPE-ANY-FAMILY](../specs/language/0004-TypeSystem.md#matching-on-a-family--type-any-family)),
and a program that never converts a value to `any` pays nothing for it
([TYPE-ANY-ZERO-COST]).

**Done.** These arms work on GC and ARC:

- scalars and sized numerics
- lists, string-keyed maps, unions, records and functions, nested to any depth
- `Result<T, E>`
- `Fiber<T>`, `Channel<T>`, `GpuBuffer<T>` and `Ptr`
- `Iterator<int>`, which selects a range
- type parameters of the enclosing function
- `any` as a catch-all
- families: `List`, `Map`, `Result`, `Function` and a generic union or record named without its arguments
- values with a type argument nothing fixed, at any depth

Dart lowers `is List`, `is Map`, `is Function`, `is List<int>` and
`is Map<String, int>` onto these arms.

`src/osprey/tests/regressions/basics/types/any_checked_scalar_arms.test.osp`
covers them (14 tests). The `failscompilation/any_*.ospo` fixtures cover the
rejections. The generated IR is byte-identical to the previous compiler for
every corpus program that does not use `any`.

Tick an item only with a corpus regression that passes under GC and ARC.

## Semantics still open

- [ ] An untyped `Error` whose payload is not a string (`Error { message: fault }` with no `Result` type in sight) is a compile error at the conversion. It could instead be selected by every `Result<T, F>` arm whose `F` is the payload's type, as an untyped `Success` already is by its payload.
- [ ] An untyped `Result` in a union variant's field is not selected by an exact arm: `Some { value: Error { message: "x" } }` declines `o: Opt<Result<int, string>>` and only a family arm (`o: Opt`) selects it. In a list literal it is (`[Success { value: 1 }]` is selected by `List<Result<int, string>>`).
- [ ] Partly known values are recognised from the static type codegen can see: the call type, constructor fields, list-literal elements and map-literal values. A value whose partial type reaches the conversion by another route falls back to its family's owner descriptor. No test shows a wrong selection, but completeness is not proven. Check: a regression for each route a value reaches `any` by (a field read, a list element read, a fiber result, an effect operation result).
- [ ] An arm that names a type parameter reads the type the call in force gave it; a generic function passed as a value is specialized and works (`apply(isA, 5)`). Codegen still has an error path, "names a type parameter no call has given a type here", for a site with no specialization. No program reaching it is known. Check: either find one and add a regression, or prove the path unreachable and remove it.
- [ ] An arm over a partly known value tests every spelling its type fills, capped at 1024. A deeper arm type fails compilation with "has too many type arguments to test". Check: a `failscompilation` fixture pins that message.
- [ ] Iterators: only a range is an iterator value, because a `map` or `filter` pipeline cannot leave the function that built it ([BUILTIN-ITER-FUSION]). If pipelines ever escape, their arms need their element type on the value.

## Flavors

- [ ] Dart: a family test (`is List`, `is Map`, `is Function`) does not promote the local. It stays `Object`.
- [ ] Dart: `is List<num>`, `is List<Widget>` and other collections of a type that has subtypes are not lowered. Exact arms test one exact type, so these need a test that walks the subtype set.
- [ ] Dart: type-indexed lookup (`context.watch<T>()`, `Provider.of<T>`), tracked in [plan 0063](0063-dart-flavor-and-flutter.md).
- [ ] Python and TypeScript: lower `isinstance(x, list)`, `isinstance(x, dict)`, `callable(x)` and `Array.isArray(x)` over a dynamic value onto family arms, and say so in each flavor's spec.
- [ ] The Clojure flavor will need `list?`, `map?`, `fn?`, `string?`, `int?` and friends. They are family and exact arms over `any`; the flavor adds no runtime type information.

## Tests in every flavor

- [ ] `any_checked_scalar_arms.test.osp` exists only in the default flavor. ML, Python and TypeScript have no twin covering exact, family, handle, type-parameter, partly known and iterator arms. Only `any_narrowing_rules.ospo` has an ML twin.
- [ ] Only the default-flavor parser gives a type arm's annotation a source position. Every other frontend that produces a type arm must do the same, or a type-parameter arm there cannot be specialized.

## Verification

- [ ] Prove in the Lean proof kernel that an erased match reads a payload only at a type its descriptor proved, and that a partly known value is selected only by an arm whose type fills it (AGENTS.md: what the kernel can verify, it must).
- [ ] Run the `any` regression and the `failscompilation/any_*` fixtures under wasm32.
- [ ] Code size rules: `src/toolchain/crates/osprey-codegen/src/monofn.rs` (629 lines) and `genfn.rs` (505 lines) were over the 500-line limit before this work and still are. Split them.
- [ ] Run `make ci` in full. In the container this work was done in, `make audit` stops because `osv-scanner` is not installed, and `make lint` was not completed. Two failures already existed before this work and remain: `osprey-types` `builtins::tests::registry_classifies_the_compilers_ambient_builtin_inventory` (needs `make downstream`) and `dart_flavor` `casts::dart_this_vtable_cast_and_nullable_scalar_is_tests`.
