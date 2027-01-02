---
mlTwins: manual
layout: page
title: "Flavors: write Osprey in the syntax you know"
description: "Write Osprey in the syntax you know: Default, ML, Python, TypeScript, Dart or Clojure today, with more on the way and your own syntax soon. Each is the same language with the same compiler, types and effects. Pick your syntax and use packages ported from your language's ecosystem."
permalink: /docs/flavors/
tags: [flavors, python, typescript, dart, ml, clojure]
---

{% from "native-capture.njk" import capture %}

## What a flavor is

A **syntax flavor**, or flavor, is a way to write Osprey. Today you can write **Default**, **ML**, **Python**, **TypeScript**, **Dart** or **Clojure**. The set is open: more are on the way, and soon you will be able to bring your own syntax or invent one.

Every flavor is the same language. The compiler parses each one into the same syntax tree, then checks and builds it the same way. So:

- **Write in the syntax you already know.** A Python developer writes `def` and `match`. A TypeScript developer writes `function` and `switch`.
- **Use packages from your own ecosystem.** Osprey ports popular libraries and keeps their names: [NumPy, PyTorch and Transformers](/docs/python/#python-packages) for Python, [Express](/docs/typescript/#express) for TypeScript. Their tests compare results with the original library.
- **Mix flavors in one project.** A Python-flavor module can import a TypeScript-flavor module. The types carry across.
- **Get the same guarantees everywhere.** Static types, checked effects, `Result` instead of exceptions, no `null`, native binaries. Clojure is the exception: it keeps its own dynamic types, `nil` and exceptions.

A flavor is **not** the original language's runtime. `osprey` compiles a Python-flavor file to a native binary; CPython never runs it. Node.js never runs a TypeScript-flavor file. Code that depends on that runtime, such as exceptions, `null` or mutable objects, does not compile. To call real CPython code, use [Python interop](/docs/python/#call-python-from-osprey-embed-a-python-library).

## One program, four flavors

Each file below compiles with `osprey <file> --run` and prints `area: 9.0`.

Default (`.osp`):

```osprey
type Shape = Circle { radius: float } | Square { side: float }

fn area(shape) = match shape {
    Circle { radius } => 3.14159 * radius * radius
    Square { side } => side * side
}

fn main() = print("area: ${area(Square { side: 3.0 })}")
```

ML (`.ospml`):

```osprey-ml
type Shape =
    Circle
        radius : float
    Square
        side : float

area shape =
    match shape
        Circle radius => 3.14159 * radius * radius
        Square side => side * side

main () = print "area: ${area (Square(side = 3.0))}"
```

Python (`.py`):

```python
# osprey: flavor=python

@union
class Shape:
    class Circle:
        radius: float

    class Square:
        side: float


def area(shape):
    match shape:
        case Circle(radius=radius):
            return 3.14159 * radius * radius
        case Square(side=side):
            return side * side


def main():
    print(f"area: {area(Square(side=3.0))}")
```

TypeScript (`.ts`):

```ts
// osprey: flavor=typescript

type Shape =
  | { kind: "circle"; radius: number }
  | { kind: "square"; side: number };

function area(shape: Shape) {
  switch (shape.kind) {
    case "circle":
      return 3.14159 * shape.radius * shape.radius;
    case "square":
      return shape.side * shape.side;
  }
}

function main() {
  console.log(`area: ${area({ kind: "square", side: 3.0 })}`);
}
```

{{ capture("/assets/images/guides/flavors-one-program.png", "The same Shape program in shapes.osp, shapes.ospml, shapes.py and shapes.ts; the terminal runs each with osprey --run and every one prints area: 9.0.", "One program in four flavors, compiled by the same compiler: each prints area: 9.0.", 1440, 920) }}

Drop a case from the `match` or `switch` and the program does not compile. The error is the same in all four:

{{ capture("/assets/images/guides/flavors-missing-arm.png", "The Python and TypeScript files with the Square case removed; the terminal shows every flavor failing with: This match on Shape has no arm for Square. Add the missing arms, or a _ arm. Each exits with status 1.", "Remove the Square case and every flavor fails with the same message.", 1440, 920) }}

## Choose a flavor

| Flavor | Looks like | File | Packages from |
| --- | --- | --- | --- |
| [Default](/docs/default/) | Rust, Swift | `.osp` | Osprey |
| [ML](/docs/ml/) | OCaml, Haskell, F# | `.ospml` | Osprey |
| [Python](/docs/python/) | typed Python | `.py` starting `# osprey: flavor=python` | NumPy, SciPy, PyTorch, Transformers, FastAPI and more |
| [TypeScript](/docs/typescript/) | TypeScript | `.ts` starting `// osprey: flavor=typescript` | Express |
| [Dart](/docs/dart/) (preview) | Dart 3, Flutter | `.dart` starting `// osprey: flavor=dart` | [Flosprey](https://flosprey.dev/) |
| [Clojure](/docs/clojure/) (preview) | Clojure 1.12 | `.clj`, one file per program | None yet |

The compiler picks the flavor from the file extension, the first-line marker, or `--flavor default|ml|python|typescript|dart|clojure`. `osprey fmt` formats every flavor except Clojure.

## Mix flavors in a project

A project lists its Python and TypeScript files in `osprey.toml`, so build scripts and other `.py` or `.ts` files in the folder are left alone:

```toml
[project]
name = "shop"
source_roots = ["src"]
python_sources = ["src/pricing.py"]
default_namespace = "shop"
entry = "src/main.osp"
```

```python
# osprey: flavor=python
# osprey: namespace=shop
# osprey: module=Pricing

__all__ = ["discounted"]


def discounted(price, percent):
    return price - price * percent / 100.0
```

```osprey
namespace shop;

import shop::Pricing::{discounted}

fn main() = print("Discounted: ${discounted(price: 80.0, percent: 25.0)}")
```

```text
Discounted: 60.0
```

`__all__` lists what the module exports; everything else is private. TypeScript files use ES `import` and `export`, listed under `typescript_sources`.

## Converting between flavors

A converter is planned: it will print a file in another flavor and refuse to write unless the result parses back to the same program. Until then, moving a file between flavors is a manual rewrite.

## Specifications

- [Language flavors](/spec/0023-languageflavors/): how every flavor lowers into the shared syntax tree.
- [ML](/spec/0024-mlflavorsyntax/), [Python](/spec/0041-pythonflavorsyntax/), [TypeScript](/spec/0054-typescriptflavorsyntax/), [Dart](/spec/0057-dartflavorsyntax/) and [Clojure](/spec/0061-clojureflavorsyntax/) syntax.
- [Error handling](/docs/error-handling/): `Result`, `Error` and `try`.
- [Osprey for AI agents](/docs/for-ai/): directives, commands and rejected constructs for coding agents.
