# Tensor backends

One `Tensor` effect, declared once and answered by two interpretations in their own files: `Cpu::onLists` on host lists and `Gpu::onGpu` on GPU buffers. `Model` performs the operations without naming either, and `generate` and `train` share `model/` as a source root. The same program in Python flavor lives in `python/`.

The editor's cross-file effect navigation is tested on these files (`osprey-lsp` `effects::tests`, [LSP-IMPLEMENTATIONS-EFFECT-HANDLERS], [LSP-DEFINITION-EFFECT-OPERATIONS], [LSP-REFERENCES-EFFECT-OPERATIONS]).

```sh
osprey src/osprey/examples/tensor_backends/generate --run
osprey src/osprey/examples/tensor_backends/train --run
osprey src/osprey/examples/tensor_backends/python/generate --run
```
