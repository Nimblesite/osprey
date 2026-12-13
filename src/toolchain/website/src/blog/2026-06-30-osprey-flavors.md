---
layout: page.njk
title: "Osprey Flavors: Any Syntax, One Language"
excerpt: "Every Osprey flavor lowers its concrete syntax tree into one canonical AST."
description: "How every Osprey source flavor shares one AST and one compiler pipeline."
modified: 2026-10-17
tags: ["blog", "language-design", "flavors", "functional-programming", "ml-syntax", "python-flavor"]
author: "Christian Findlay"
readingTime: 3
image: /assets/images/blog/osprey-flavors.png
imageWebp: /assets/images/blog/osprey-flavors.webp
imageAlt: "Multiple cyan syntax streams converging into a single luminous AST core on a midnight-blue background."
---

A flavor is a surface syntax, not a separate language. Each flavor parses its
own concrete syntax tree and lowers it into the canonical `osprey_ast::Program`;
type checking, effect checking and code generation only ever see that AST. A new
syntax is a new frontend, and every flavor gets the whole language. Osprey ships
these today:

- **Default (`.osp`)** uses braces, `fn`, named arguments and familiar calls.
- **ML (`.ospml`)** uses layout, curry-by-default functions and whitespace
  application.
- **Python flavor (`.py`)** looks like typed Python, with decorators and `with`
  for effects. It is Osprey compiled by `osprey`; CPython never runs it.

```osprey
fn add(x) = fn(y) => x + y
```

```osprey-ml
add x y = x + y
```

The compiler tests these explicit-curry forms for AST equivalence. A Default
multi-parameter function, such as `fn add(x, y)`, is intentionally different:
it accepts two arguments at once rather than returning a function.

{% figure "/assets/images/guides/flavors-one-program.png", "Four side-by-side panels showing the same Shape area program written in Default (.osp), ML (.ospml), Python (.py), and TypeScript (.ts) flavors, with terminal runs all printing area: 9.0.", "One program written in Default, ML, Python, and TypeScript flavors, lowering to the same canonical AST and printing area: 9.0." %}

ML layout and matching are available in runnable examples:

```osprey-ml
classify n =
    match n
        0 => "zero"
        1 => "one"
        _ => "many"
```

Flavor selection works per file through `.osp` or `.ospml`, a leading source marker such as `# osprey: flavor=python`, or `--flavor` for a single-file build. A project can mix flavors and import across them.

Default and ML support `effect`, `perform`, `handle` and `handler`, and the Python flavor spells the same effects with `@effect` classes, `perform(...)`, handler classes and `with`; see [Effect Handlers You Can Call](/blog/2026-10-05-effect-handlers-you-can-call/).

{% figure "/assets/images/guides/flavors-missing-arm.png", "Terminal output showing all four Osprey flavors emitting the same compile-time exhaustiveness error when the Square arm is omitted from match Shape.", "Because every flavor shares one type checker, removing the Square arm emits the exact same diagnostic across all four syntaxes." %}

See the [tested examples](https://github.com/Nimblesite/osprey/tree/main/src/osprey/tests/regressions)
and [language-flavor specification](/spec/0023-languageflavors/).
