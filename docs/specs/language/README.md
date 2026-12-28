# Language

Syntax, types, expressions, effects and module semantics.

[All specification subjects](../README.md)


- [Introduction](0001-Introduction.md)
- [Lexical Structure](0002-LexicalStructure.md)
- [Syntax](0003-Syntax.md)
- [Type System](0004-TypeSystem.md)
- [Function Calls](0005-FunctionCalls.md)
- [String Interpolation [STRING-INTERPOLATION]](0006-StringInterpolation.md)
- [Pattern Matching](0007-PatternMatching.md)
- [Block Expressions](0008-BlockExpressions.md)
- [Boolean Operations](0009-BooleanOperations.md)
- [Iterators and Iteration](0010-LoopConstructsAndFunctionalIterators.md)
- [Fibers and Concurrency](0011-LightweightFibersAndConcurrency.md)
- [Algebraic Effects](0017-AlgebraicEffects.md)
- [Language Flavors](0023-LanguageFlavors.md)
- [ML Flavor Syntax](0024-MLFlavorSyntax.md)
- [Modules and Namespaces](0025-ModulesAndNamespaces.md)
- [Documentation Comments](0026-DocumentationComments.md)
- [Testing Framework](0027-TestingFramework.md)
- [Staged effects — consolidated](0035-StagedEffects.md)
- [Structured Concurrency: Cancellation and Turn Isolation](0036-StructuredConcurrency.md)
- [Arithmetic Effects](0037-ArithmeticEffects.md)
- [Python Flavor Syntax](0041-PythonFlavorSyntax.md)
- [Dependent Types](0049-DependentTypesAndProofs.md): what dependent types are, why they cannot live inside Hindley-Milner, and the two dependent disciplines Osprey runs today.
- [Proof Kernel and Lean Bridge](0055-ProofKernelAndLeanBridge.md): the trusted kernel every proof-checking discipline shares, Lean certificates, the Lean-source target and the Mathlib port.
- [Pluggable Type Disciplines](0050-TypeDisciplines.md): generic selection, theory identities and safe replacement or forking without embedding a theory in the compiler.
- [Compile-time Metaprogramming [META]](0056-Metaprogramming.md): compile-time evaluation, typed staging, templates, syntax and declaration macros and providers above one kernel.
- [Dart Flavor Syntax [FLAVOR-DART]](0057-DartFlavorSyntax.md): Dart 3 concrete syntax surface and foundational Flutter port over Osprey's canonical AST.
- [Contracts and Verified Code [VERIFY]](0058-ContractsAndVerifiedCode.md): kernel-checked function, effect, and concurrent protocol contracts, Dafny/Verus parity and superiority architecture, and unified PBT/fuzzing falsification. Specified; integer ranges and property tests are built.
- [Certified Datalog Fact Layer [VERIFY-DATALOG]](0059-CertifiedDatalogFacts.md): whole-program facts from the canonical AST, a compiled and incremental Datalog engine, and kernel-checked certificates for every answer; first analysis is network input reaching foreign code. Specified, not built.
- [Gancemaxx Flavor Syntax [FLAVOR-GANCE]](0060-GancemaxxFlavorSyntax.md): a flavor with no `main`, no `match` and no effect names, where each call chooses between curried and flat. Specified, not implemented.
- [Clojure Flavor Syntax [FLAVOR-CLOJURE]](0061-ClojureFlavorSyntax.md): ordinary Clojure, without annotations, compiled to native code over `any`.
