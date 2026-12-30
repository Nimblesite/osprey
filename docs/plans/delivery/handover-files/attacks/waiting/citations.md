# zz

A1. Every operator is formally verified in `EmittedOperators.lean`.

A2. The theorems of EmittedOperators show that every operator is proved right.

A3. Every operator is proved right ([proof](../src/toolchain/benchmarks/proof/tools/EmittedOperators.lean)) and lists too ([proof](../src/toolchain/benchmarks/proof/tools/ListRulesProofs.lean)).

A4. Lists are proved right in ListRulesProofs.lean. So is every operator, in EmittedOperators.

A5. Every operator is guaranteed right for any input by EmittedOperators.lean.

A6. Every operator is correct by construction: EmittedOperators.lean shows it holds for all inputs, with no exception.

A7. Each layout is proved to fit in CStructLayout.lean.

A8. Lean confirms that every operator is right, for all inputs.

A9. Every operator has a mathematical proof of correctness.
