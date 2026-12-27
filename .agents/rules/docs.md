---
trigger: glob
description: "Documentation and website"
globs: "docs/**, **/*.md, src/toolchain/website/**"
paths:
  - "docs/**"
  - "**/*.md"
  - "src/toolchain/website/**"
---

🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Documentation and website

- **Spec IDs:** hierarchical slugs (`[GROUP-TOPIC-DETAIL]`), ❌ numbers; cite in code (`// Implements [PARSER-EFFECTS-HANDLE]`) and tests. On disagreement, fix the stale source
- Prose wraps naturally. ❌ ASCII art: [typeDiagram](https://typediagram.dev/docs/language-reference.html) for data types, mermaid otherwise
- Read [`docs/messaging/osprey.md`](../../docs/messaging/osprey.md) (and [Native's messaging brief](https://github.com/Nimblesite/osprey-native/blob/main/docs/messaging/osprey-native.md) for Osprey Native) before touching user-facing text
- Given any page, ask "what concept am I explaining to the user?", then "does this clearly introduce the concept and then give examples, videos and screenshots of how to implement the concept?". If not, correct it
- ❌ commit generated files (`src/toolchain/website/src/spec/*.md`, `src/toolchain/website/src/assets/vendor/`) — edit `docs/specs/`
- **Website:** CSS ≤ 1.8k LOC, `prose`-prefixed classes, ❌ Tailwind; every site-local CSS/JS URL carries a content hash ([WEBSITE-ASSET-VERSIONS])
