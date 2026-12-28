# Notice

`@osprey/overwatch` is an original Osprey implementation released under the MIT
License by **NIMBLESITE PTY LTD, Australia**. The shared UI in `ui/vendor/`
bundles `@osprey/native` and `@osprey/graphics` sources (MIT, NIMBLESITE PTY LTD).

The fixtures in `fixtures/` were written for it. Some in `fixtures/real/` and
`fixtures/false-flags/` are short excerpts from these repositories, all under the
MIT License:

- [Osprey](https://github.com/Nimblesite/osprey) and
  [Osprey Native](https://github.com/Nimblesite/osprey-native), Copyright (c)
  2025-2026 NIMBLESITE PTY LTD, Australia
- [Deslop](https://github.com/Nimblesite/Deslop), Copyright (c) 2026 NIMBLESITE
  PTY LTD
- [SharpLsp](https://github.com/Nimblesite/SharpLsp), Copyright (c) 2026
  Christian Findlay

No third-party source code is redistributed.

## The embedding model

Overwatch asks an embedding model what functions and tests mean. Neither the
model nor the program that runs it is part of this package. A person installs
both, or [`scripts/embedder.sh`](scripts/embedder.sh) downloads them to the
machine it runs on:

- [Ollama](https://github.com/ollama/ollama), under the
  [MIT License](https://github.com/ollama/ollama/blob/main/LICENSE)
- [EmbeddingGemma](https://ai.google.dev/gemma/docs/embeddinggemma) by Google.
  Gemma is provided under and subject to the Gemma Terms of Use found at
  <https://gemma.ai/resources/terms/>

[`fixtures/vectors.txt`](fixtures/vectors.txt) holds what EmbeddingGemma said
about the texts of the fixtures, so that the tests need no model. It holds
outputs of the model and no part of the model. The Gemma Terms of Use, as last
modified on 1 April 2026, say: "Google claims no rights in Outputs you generate
using Gemma", and "Outputs are not deemed Model Derivatives".
