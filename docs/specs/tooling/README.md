# Developer tooling

Language server, editor, documentation and test tools.

[All specification subjects](../README.md)


- [Language Server & Editor Integrations](0020-LanguageServerAndEditors.md)
- [Debugger](0021-Debugger.md)
- [CPU Profiler](0028-Profiler.md)
- [Documentation tools](DocumentationTools.md)
- [Editor integration and distribution](EditorIntegration.md)
- [Test runner and editor integration](TestRunner.md)
- [Symbolic bug hunting with KLEE](SymbolicExecution.md)
- [Math to code [MATH-CODE]](MathToCode.md): native Osprey formulas, source-derived Lean proofs, and the Lean importer.
- [IR to Lean [IR-LEAN]](IrToLean.md): the compiler's IR read through MLIR into a Lean semantics, the ledger theorem for every run, and theorems about emitted functions.
- [Macro tooling [LSP-MACRO]](MacroTooling.md): diagnostics, navigation, expansion views and debugging for code that uses macros.
- [Formal verification coverage [PROOF-COVERAGE]](ProofCoverage.md): the share of each crate, the C runtime and emitted IR that CI proof gates verify, totalled across the repository and gated on a floor.
- [Overwatch [OVERWATCH]](Overwatch.md): vector-indexed overfitting hunter written in Osprey (CLI, MCP, and LSP) that partitions code and tests incrementally, scans every code function against test-only neighbors, and emits an overfitting report.

