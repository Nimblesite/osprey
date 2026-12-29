---
trigger: glob
description: "Documentation and website"
globs: "docs/**, **/*.md, src/toolchain/website/**"
paths:
  - "docs/**"
  - "**/*.md"
  - "src/toolchain/website/**"
---

# Documentation and website

- 🚨 [What makes a proof real](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)
- 📣 Before user-facing text: [messaging brief](../../docs/messaging/osprey.md), or [Native's](https://github.com/Nimblesite/osprey-native/blob/main/docs/messaging/osprey-native.md)
- 💡 One page = one concept, introduced clearly, then examples, videos and screenshots
- 🏷 Spec IDs = hierarchical `[GROUP-TOPIC-DETAIL]`, ❌ numbers. Cite in code (`// Implements [ID]`) and tests. Disagree → fix the stale one
- 📐 [typeDiagram](https://typediagram.dev/docs/language-reference.html) for data types, else mermaid. ❌ ASCII art, ❌ hard-wrapped prose
- 🏭 ❌ Commit generated pages (`website/src/spec/*.md`, `assets/vendor/`): edit `docs/specs/`
- 🎨 CSS ≤ 1.8k LOC, `prose` classes, ❌ Tailwind. Content hash in local CSS/JS URLs ([WEBSITE-ASSET-VERSIONS])
