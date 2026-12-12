# @osprey/ir-lean

IR to Lean ([IR-LEAN-TRANSLATE]): turns MLIR's LLVM dialect, as `mlir-translate --import-llvm | mlir-opt --mlir-print-op-generic` prints the compiler's own IR, into a Lean `LlvmSubset.Module`. Theorems about that module are then checked by Osprey's proof kernel, so a proof is about the code the compiler actually emitted, not a model of it.

| Function | What it gives |
| --- | --- |
| `Emit::lean_module(source, namespace, wanted, allow_declared)` | The module as Lean source in `namespace`; `wanted` limits translation to symbols with those prefixes, `allow_declared` makes bodyless declarations callable |
| `Emit::coverage(source, wanted, allow_declared)` | One `IR-LEAN-COVERAGE` row per defined function: instruction count, whether it is translated, its Lean names ([PROOF-COVERAGE-IR]) |
| `Ops::instr`, `Ops::term`, `Ops::is_term`, `Ops::EXTERNS` | One operation or terminator as an `Instr` or `Term`, and the runtime entry points `LlvmSubset.Ext` models |
| `Types::ty`, `Types::reg`, `Types::regs`, `Types::block`, `Types::collect` | Types, value and block numbers as Lean terms |

Every result is a `Result`. A function using an operation or type outside the subset becomes the empty function `⟨[]⟩`, with the refusal and the line beside it, never a guess.

```python
from ir_lean import Emit

match andThen(readFile("emitted.mlir"), lambda source: Emit.lean_module(source, "Emitted", [], False)):
    case Success(value=lean):
        print(lean)
    case Failure(error=message):
        print(message)
```

The `ir_lean` command line in [src/osprey/examples/proof/ir_lean](../../examples/proof/ir_lean) wraps it for the proof gates (`scripts/proof/*-ir-lean.sh`). It depends on `@osprey/xdsl` for the MLIR reader.

## Origin and license

Original Osprey code, not a port of another project. MIT, Copyright NIMBLESITE PTY LTD, Australia; see [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).
