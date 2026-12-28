# Module and namespace assertion suites

Thirteen Default/ML twin pairs covering [Modules and Namespaces](../../../../docs/specs/language/0025-ModulesAndNamespaces.md).
Each pair is one program written on two surfaces and held to ONE golden, so
every claim below is asserted twice and the two flavors must print the same bytes
([FLAVOR-IR-EQUIV](../../../../docs/specs/language/0023-LanguageFlavors.md)).

| Pair | Spec sections |
| --- | --- |
| `namespace_surface` | `[MODULES-NAMESPACE]` `[MODULES-FILE-SCOPED-NAMESPACE]` `[MODULES-FLAVOR-PROJECTION]` |
| `module_boundary` | `[MODULES-MODULE]` `[MODULES-EXPORTS]` |
| `import_resolution` | `[MODULES-IMPORT]` `[MODULES-RESOLUTION]` |
| `signature_ascription` | `[MODULES-SIGNATURE]` `[MODULES-EXPORTS]` |
| `state_module_cells` | `[MODULES-STATE]` `[MODULES-STATE-MODULE]` `[MODULES-STATE-SOURCE-OF-TRUTH]` |
| `module_effects_rows` | `[MODULES-EFFECTS]` |
| `module_data_types` | `[MODULES-MODULE]` `[MODULES-EXPORTS]` with records, unions and generics |
| `module_composition` | `[MODULES-ABI]` `[MODULES-PROJECT]` with fibers, iterators and `Result` |
| `file_scope_bindings`, `file_scope_generic_binding` | `[MODULES-FILE-SCOPE-BINDING]` `[MODULES-INIT]` |
| `module_effect_records` | `[MODULES-EFFECTS]` — regression: a field read on an effect result inside a module function took another record's layout when two records declare the field |
| `cross_namespace_patterns` | `[MODULES-RESOLUTION]` — regression (#282): a union declared in one namespace is matched in another through its qualified constructors on both surfaces |
| `ml_layout_depth` | `[FLAVOR-ML-LAYOUT]` `[MODULES-FLAVOR-PROJECTION]` — four nesting levels, an indented import selection, an effect declared four segments deep |

Rejection paths are not here. A must-reject module program never reaches
codegen, so it cannot carry a golden; those live as source-driven diagnostics in
[`src/toolchain/crates/osprey-project/tests/module_diagnostics.rs`](../../../toolchain/crates/osprey-project/tests/module_diagnostics.rs),
which asserts each message on BOTH surfaces. Note that
`src/osprey/examples/failscompilation/` is the wrong home for them: that corpus is graded by
parse → type-check → codegen and never runs `osprey_project::assemble`, so a
module-assembly rejection written there would be graded on a path that cannot
produce it.

## Handler boundaries

The effect suites use the current callable and block-scoped forms. A handler installer can use a block-scoped `handle Feed` followed by `body()`; a reusable policy can return `handler Feed { read => reading }` and be applied as `policy(work)`. ML uses the same operations with layout syntax. File-scope installation and the former `handle ... in/do ...` syntax are rejected.

Module regressions live in [`module_defects.rs`](../../../toolchain/crates/osprey-project/tests/module_defects.rs) and [`effect_installer_defects.rs`](../../../toolchain/crates/osprey-cli/tests/effect_installer_defects.rs). Their assertions cover namespace contributions, entry points, generic handler results, curried callbacks, and state captures. Consult [the effects plan](../../../../docs/plans/safety/algebraic-effects-and-structured-concurrency.md) for current effects limitations.

The `file_scope_generic_binding` twins additionally pin declaration scope through direct calls, aliases, higher-order calls, iterator callbacks and typed record fields. They distinguish global storage from shadowing caller values and genuine local closure captures. Curried calls retain their caller arguments, nested calls use independent type instantiations, and an effect transcript proves first argument → body → second argument ordering with no duplicated work. Both flavors share one exact golden under every supported target and memory backend.
