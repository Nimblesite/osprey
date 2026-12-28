# Matching on type over `any`

An arm over an erased `any` selects a value by its type
([TYPE-ANY-REIFIED](../../specs/language/0004-TypeSystem.md#matching-on-type--type-any-reified))
or by its generic family
([TYPE-ANY-FAMILY](../../specs/language/0004-TypeSystem.md#matching-on-a-family--type-any-family)),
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

Dart lowers `is List`, `is Map`, `is Function` and `is List<int>` onto these
arms.

`src/osprey/tests/regressions/basics/types/any_checked_scalar_arms.test.osp`
covers them (14 tests). The `failscompilation/any_*.ospo` fixtures cover the
rejections. The generated IR is byte-identical to the previous compiler for
every corpus program that does not use `any`.

Tick an item only with a corpus regression that passes under GC and ARC.

## Rules

- **Nothing about `any` goes in the AST** ([TYPE-ANY-NOT-IN-AST](../../specs/language/0004-TypeSystem.md)): no node, field, flag, method or special case. `osprey-ast/tests/no_any.rs` fails CI on one.
- **Osprey is strongly typed.** Types are inferred wherever they can be. A value of unknown type is an `any`, which reaches typed code only through an arm that tested it. In Clojure the lowering writes that arm, so the programmer never does. Each wrong type and each leak has a test with its exact error.
- **Working Clojure examples, or it isn't done.** This plan stays open until real Clojure programs in `src/osprey/examples/clojure` build, run and print exactly the expected output in CI, in every memory mode, reading `any` values with `list?`, `map?`, `string?` and friends. They are programs a Clojure programmer would recognise, not snippets. No Clojure item is ticked without its running example.
- **Clojure is CST only.** The flavor has its own syntax tree, is built the way the Python flavor is, and lowers to the AST that exists. The AST does not change for it. It uses `any` freely, because that is how the language works.

## Semantics still open

- [x] Exact and family arms select `Error { message: error }` by its error type, also in union fields and list literals. Until 28 December 2026 `Error { message: 404 }` was refused on its way to `any`; it is now erased as `Result<_, int>`, and every arm of that error type selects it. Pinned by `any_partly_known.test.osp`. (Fixed in the commit that ticks this line.)
- [x] A partly known value keeps what is known on every route to `any`: a field, a list or map read and each builtin that hands elements on, a `match`, `?:`, a fiber result and an operation result. Two routes lost it and the arm was passed over: a map read, and a `match` or `?:` over a list read. Pinned by `any_partly_known.test.osp`. (Fixed in the commit that ticks this line.)
- [x] An arm that names a type parameter which the call leaves open compiles. `isA(5, None)`, `isA([1], [])` and a phantom `isA<T>(5)` reached "names a type parameter no call has given a type here" and did not build. Such an arm now selects the values that leave the same argument open, and the error path is gone. Pinned by `any_partly_known.test.osp`. (Fixed in the commit that ticks this line.)
- [x] An arm type that more than 1024 partly known types fill is refused by the checker, at the arm, so the editor shows it too. It was found in code generation, without a position. Pinned by `failscompilation/any_deep_arm.ospo`. (Fixed in the commit that ticks this line.)
- [ ] Iterators: only a range is an iterator value, because a `map` or `filter` pipeline cannot leave the function that built it ([BUILTIN-ITER-FUSION]). If pipelines ever escape, their arms need their element type on the value.

## Flavors

- [ ] Dart: a family test (`is List`, `is Map`, `is Function`) does not promote the local. It stays `Object`.
- [x] Dart: `is num`, `is List<num>`, `is List<int?>`, `is List<Shape>` and nested collections test every type their values can be held at. They were true for every list: a `List<String>` was a `List<num>`. A test for a family member's list, or for a map whose keys are not `String`, is refused, because the value does not hold the answer. Pinned by `dart_flavor/erased_tests.rs`. (Fixed in the commit that ticks this line.)
- [x] Dart: 24 type tests against 28 values answer as Dart does, wherever the test stands (`if`, `while`, `!`, `?:`, `&&`, `||`, and over values read from a list, a map, a field or a closure). Two answers were wrong and are fixed: an empty typed map literal lost its written type, so `<String, int>{}` was a `Map<String, String>`, and `is List<Object>` took a `List<int?>`; that test is refused now. Pinned by `dart_flavor/erased_matrix.rs`. (Fixed in the commit that ticks this line.)
- [x] Dart: `is List<double>`, every `is Set` and every `is Map<K, V>` that names a key or value type are refused with their own message, as `is List<Object>` is. They answered `true` for a `List<num>`, a list and an int-keyed map, where Dart says `false`. Pinned by `dart_flavor/erased_matrix.rs` and `failscompilation/dart_type_test_without_answer.ospo`. (Fixed in the commit that ticks this line.)
- [x] Dart: `v == null`, `v != null`, `v ?? x` and `v ??= x` work on a `dynamic`, which starts as `null` where no value is written. `v == null` was refused as a constructor pattern nobody wrote, at the wrong line, and a `String?` holding `null` was not `null` once it was in a `dynamic`. Pinned by `dart_flavor/erased_null.rs`: 12 ways to ask against 22 values. (Fixed in the commit that ticks this line.)
- [ ] Dart: answer the refused tests instead: `is List<double>` once a list says that its elements are `num`, `is Set<T>` once a set is not held as a list, and `is Map<String, V>` once a map says its key type. Check: move each from the refused list to the answered table in `dart_flavor/erased_matrix.rs`.
- [ ] Dart: a `num` variable holds a `double`, so `num n = 1; Object o = n;` makes `o is int` `false` and `o is double` `true`, where Dart says the opposite. Check: a row for `n` in `dart_flavor/erased_matrix.rs`.
- [ ] Dart: list literals that mix types are refused before any test runs: `<num>[1, 2.5]`, `List<int?> x = [1, null]` and `[1, 'a']`.
- [ ] Dart: a `Set` is held as a list, so `is List` is `true` for one where Dart says `false`. Check: a set in the values of `dart_flavor/erased_matrix.rs`.
- [ ] Dart: type-indexed lookup (`context.watch<T>()`, `Provider.of<T>`), tracked in [the Dart plan](../flavors/dart-flavor.md).
- [x] Python and TypeScript: `isinstance(x, list)`, `isinstance(x, dict)`, `callable(x)` and `Array.isArray(x)` lower onto family arms ([FLAVOR-PYTHON-FAMILY-TEST], [FLAVOR-TS-ISARRAY]). Pinned by `family_questions.test.osp` and its Python and TypeScript twins. (Fixed in the commit that ticks this line.)
- [x] Clojure: `list?`, `map?`, `fn?`, `string?`, `int?` and friends are arms over `any`; the flavor adds no runtime type information. Four programs in `src/osprey/examples/clojure` print what Clojure prints, under garbage collection and reference counting, checked by `clojure_flavor.rs`. `--memory=ownership` refuses them, because Clojure code shares its values. The rest is in [the Clojure plan](../flavors/clojure-flavor.md). (Fixed in the commit that ticks this line.)

- [x] A project turns `any` off with `any-type = "deny"` ([TYPE-ANY-OFF](../../specs/language/0004-TypeSystem.md#turning-any-off--type-any-off)), in the compiler and the editor and in every flavor. Pinned by `osprey-types/src/any_type_tests.rs` and `osprey-cli/tests/cases/lint_contracts.rs`. (Fixed in the commit that ticks this line.)
- [x] The AST crate had one special case for `any`, `TypeExpr::mentions_any`. It is in the checker now, and `osprey-ast/tests/no_any.rs` keeps the next one out. (Fixed in the commit that ticks this line.)

## Tests in every flavor

- [ ] `any_checked_scalar_arms.test.osp` exists only in the default flavor (parked: needs a new surface). ML has no annotation-pattern spelling (`n: int =>`; `ml_any_narrowing_rules.ospo` says the same), and the Python and TypeScript frontends build no `Pattern::TypeAnnotated`, so none of them can write a type arm. A twin waits for the user to lift stabilization mode for that surface. Only `any_narrowing_rules.ospo` has an ML twin.
- [ ] Only Default and Dart build type arms (`Pattern::TypeAnnotated`). Dart's come from `TypeExpr::named` with no source position (`dart/lower_expr.rs`, `lower_forms.rs`, `try_lower.rs`), so a type-parameter arm there cannot be specialized; parked with [the Dart flavor](../flavors/dart-flavor.md).

## Verification

- [ ] Prove in the Lean proof kernel that an erased match reads a payload only at a type its descriptor proved, and that a partly known value is selected only by an arm whose type fills it (AGENTS.md: what the kernel can verify, it must).
- [x] Run the `any` regression and the `failscompilation/any_*` fixtures under wasm32 (verified 2026-12-15: `any_checked_scalar_arms.test.osp` matches golden on `--target=wasm32 --memory=arc` under `wasmtime`; all 7 `any_*.ospo`/`ml_any_*.ospo` fixtures rejected).
- [x] Code size rules: `src/toolchain/crates/osprey-codegen/src/monofn.rs` (472 lines, tests moved to `monofn/tests.rs`) and `genfn.rs` (`de688fab0`, 480 lines, aliases/tests moved to `genfn/{aliases,tests}.rs`) are both under the 500-line limit.
- [ ] Run `make ci` in full. In the container this work was done in, `make audit` stops because `osv-scanner` is not installed, and `make lint` was not completed. Two failures already existed before this work and remain: `osprey-types` `builtins::tests::registry_classifies_the_compilers_ambient_builtin_inventory` (needs `make downstream`) and `dart_flavor` `casts::dart_this_vtable_cast_and_nullable_scalar_is_tests`.
