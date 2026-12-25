# Compiler

Target lowering, generated ABIs and debug artifacts.

[All specification subjects](../README.md)


- [Targets [TARGET]](Targets.md): the target description, the emitter contract, external targets, verified output hooks and quarantined unsafe mode.
- [Soft-Coded Output IR [SOFT-IR]](SoftCodedIR.md): unified multi-stage comptime IR emission (`Emit<T>` + `LowerReflect`), compiler-level user-specified targets, scoped lowering hooks with full type/effect/ownership/proof context, and mandatory output formal verification (`EmissionCertificate`). Specified, not built.
- [Security and Sandboxing](0016-SecurityAndSandboxing.md)
- [Memory Management](0018-MemoryManagement.md)
- [Foreign Function Interface](0019-ForeignFunctionInterface.md)
- [WebAssembly Target [WASM-TARGET]](0022-WebAssemblyTarget.md)
- [Android code generation](AndroidCodegen.md)
- [Compiler debug artifacts](DebugArtifacts.md)
- [iOS code generation](iOSCodegen.md)
- [Embedded targets [TARGET-EMBEDDED]](EmbeddedTargets.md)
- [KLEE code generation](KleeCodegen.md)
- [Expansion engine [EXPAND]](ExpansionEngine.md): the language-neutral engine that runs macros and Level-1c soft-coded emitters/hooks, enforces hygiene and validation, and caches expansions.
