# Developer tooling

Language server, editor, documentation and test tools.

[All specification subjects](../README.md)


- [Language Server & Editor Integrations](0020-LanguageServerAndEditors.md)
- [Error messages [ERROR-MESSAGES]](ErrorMessages.md): how a message is worded, the same in every flavor, and why a program with an error never builds.
- [Debugger](0021-Debugger.md)
- [CPU Profiler](0028-Profiler.md)
- [Documentation tools](DocumentationTools.md)
- [Editor integration and distribution](EditorIntegration.md)
- [Test runner and editor integration](TestRunner.md)
- [Symbolic bug hunting with KLEE](SymbolicExecution.md)
- [Math to code [MATH-CODE]](MathToCode.md): native Osprey formulas, source-derived Lean proofs, and the Lean importer.
- [IR to Lean [IR-LEAN]](IrToLean.md): the compiler's IR read through MLIR into a Lean semantics, and explanatory theorems about emitted functions.
- [Macro tooling [LSP-MACRO]](MacroTooling.md): diagnostics, navigation, expansion views and debugging for code that uses macros.
- [Formal verification coverage [PROOF-COVERAGE]](ProofCoverage.md): the share of each crate, the C runtime and emitted IR that CI proof gates verify, totalled across the repository and gated on a floor.
- [Proof guard [PROOF-GUARD]](ProofGuard.md): fails the build on a proof that is not run, not about shipped code, incomplete or empty, and on a document that claims a proof nobody can point to.
- [Overwatch [OVERWATCH]](Overwatch.md) (🛑 broken, out of CI: [#958](https://github.com/Nimblesite/osprey/issues/958)): finds functions that recognise the inputs of their own tests instead of computing an answer, with its command line, CI gate, MCP and language servers.
- [Deezl [DEEZL]](Deezl.md): definitions of languages, written in Osprey, that become compilers from those languages to Osprey, and how each is tested.
