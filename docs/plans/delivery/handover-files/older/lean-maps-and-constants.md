# Handover: Lean maps and constants (2026-12-27)

Branch `feat/overwatch-and-proof-kernel`. Nothing unpushed.

## Pushed
- e952f43f, item 2 of the list. `written_as` in `osprey-lean/src/tree/values.rs` checks every kind of term that says its type, not only names and calls of definitions. 13 kinds got through on the tip: a list from a function parameter or a constant as a `Map`, a bare value of any kind as an `Option`, `toString` of a list. Also refused now: a definition passed by its bare name as a function, and `s ++ x` with a number `x`. Spec: `[MATH-CODE-TREE-TYPES]`.
- Tests: `refused/list_fn_as_map.lean`, `refused/list_constant_as_map.lean`, `agree/shown_parts.lean`, and three tables in `tests/trees.rs`. Two expected messages in `tests/refusals.rs` changed, because the refusal now names both types.
- Ran: osprey-lean tests, clippy, `tree-holes.sh`, `proof-guard.sh`. The Rust from `type_rules.lean`, `positivity.lean` and the agree sources is byte for byte what it was. No CI run.
- Issue #959: a record that names a field twice. The crash is confirmed on released 0.51.2.

## Not started or on hold
- **Slowdown on gcdsum and tak:** on hold, AG owns the proof files. `builder/arithmetic-slowdown.patch` is unchanged and applied cleanly on 626fe439. The memory blow-up is NOT solved. An untested idea: the broken copy leaves `divSigned_every` / `remSigned_every` comparing `sdiv` with `srem` on unknown numbers, which the kernel may unfold for ever. Check the instruction lists of the function against literals first, inside `first | ...` so that a failure stops the proof there.
- **Claims from the six deleted waiting files:** not started, see `builder/README.md` section 3.
- **Whole number constants on the emitted IR:** not started by me. Start from `ir-to-lean.md` and `ir-to-lean-compare-code.patch`. New proof files only. The signer wants the whole lowering of "compare with a literal", from the AST node to the emitted lines, generated from Lean.
- **C runtime IR per release target:** not started.
- **Attack on the score tool fix:** not started.
