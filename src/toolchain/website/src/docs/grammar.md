---
layout: page
permalink: /docs/grammar/
title: "Osprey grammar railroad diagram"
description: "Every rule of Osprey's default syntax as a railroad diagram, generated from the parser's own tree-sitter grammar on each site build."
tags:
- grammar
- syntax
- railroad diagram
- ebnf
---

# Grammar

A railroad diagram draws a grammar as tracks: start at the left of a rule, follow any track to the right, and the words you pass make valid Osprey. A branch is a choice, a loop back is a repeat, and a rounded box names another rule you can follow from its own diagram. The diagrams below cover every rule of Osprey's default syntax, the `.osp` flavor. The other flavors lower to the same language, so the [ML](/spec/0024-mlflavorsyntax/) and [Python](/docs/flavors/) flavors have their own syntax pages.

The site generates these diagrams from the parser's own grammar, [`tree-sitter-osprey`](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/tree-sitter-osprey), every time it builds, so they always match the compiler you download. Precedence and field names shape the syntax tree but not which text parses, so the diagrams leave them out. The [syntax specification](/spec/0003-syntax/) explains what each construct means.

{% for rule in grammar.diagrams %}
```mermaid
railroad-ebnf-beta
{{ rule | safe }}
```
{% endfor %}

## The grammar as EBNF

The same {{ grammar.rules }} rules as text. Paste them into a tool such as [Railroad Diagram Generator](https://www.bottlecaps.de/rr/ui) to explore them interactively. Text between `? /` and `/ ?` is a regular expression for a token.

<details>
<summary>Show the EBNF</summary>

```text
{{ grammar.ebnf | safe }}
```

</details>

Thanks to [@mingodad](https://github.com/mingodad) for suggesting a railroad diagram in [#47](https://github.com/Nimblesite/osprey/issues/47).
