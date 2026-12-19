---
mlTwins: manual
layout: page
title: "Flavors: write Osprey in the syntax you know"
description: "Write Osprey in the syntax you know: Default, ML, Python, TypeScript or Dart today, with more on the way and your own syntax soon. Each is the same language with the same compiler, types and effects. Pick your syntax and use packages ported from your language's ecosystem."
permalink: /docs/flavors/
tags: [flavors, python, typescript, dart, ml]
---

{% from "native-capture.njk" import capture %}

## What a flavor is

A **syntax flavor**, or flavor, is a way to write Osprey. Today you can write **Default**, **ML**, **Python**, **TypeScript** or **Dart**. The set is open: more are on the way, and soon you will be able to bring your own syntax or invent one.

Every flavor is the same language. The compiler parses each one into the same syntax tree, then checks and builds it the same way. So:

- **Write in the syntax you already know.** A Python developer writes `def` and `match`. A TypeScript developer writes `function` and `switch`.
- **Use packages from your own ecosystem.** Osprey ports popular libraries and keeps their names: [NumPy, PyTorch and Transformers](#python-packages) for Python, [Express](#typescript-flavor) for TypeScript. Their tests compare results with the original library.
- **Mix flavors in one project.** A Python-flavor module can import a TypeScript-flavor module. The types carry across.
- **Get the same guarantees everywhere.** Static types, checked effects, `Result` instead of exceptions, no `null`, native binaries.

A flavor is **not** the original language's runtime. `osprey` compiles a Python-flavor file to a native binary; CPython never runs it. Node.js never runs a TypeScript-flavor file. Code that depends on that runtime, such as exceptions, `null` or mutable objects, does not compile. To call real CPython code, use [Python interop](/docs/python/interop/).

## One program, every flavor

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

{{ capture("/assets/images/guides/flavors-one-program.png", "The same Shape program in shapes.osp, shapes.ospml, shapes.py and shapes.ts; the terminal runs each with osprey --run and every one prints area: 9.0.", "One program in every flavor, compiled by the same compiler: each prints area: 9.0.", 1440, 920) }}

In every flavor, drop a case from the `match` or `switch` and the program does not compile. The error is the same in every flavor:

{{ capture("/assets/images/guides/flavors-missing-arm.png", "The Python and TypeScript files with the Square case removed; the terminal shows every flavor failing with: This match on Shape has no arm for Square. Add the missing arms, or a _ arm. Each exits with status 1.", "Remove the Square case and every flavor fails with the same message.", 1440, 920) }}

## Choose a flavor

| Flavor | Looks like | File | Packages from |
| --- | --- | --- | --- |
| Default | Rust, Swift | `.osp` | Osprey |
| ML | OCaml, Haskell, F# | `.ospml` | Osprey |
| Python | typed Python | `.py` starting `# osprey: flavor=python` | NumPy, SciPy, PyTorch, Transformers, FastAPI and more |
| TypeScript | TypeScript | `.ts` starting `// osprey: flavor=typescript`, or listed in `osprey.toml` | Express |
| Dart | Dart 3, Flutter | `.dart` starting `// osprey: flavor=dart`, or listed in `osprey.toml` | [Osprey Flutter](https://github.com/Nimblesite/osprey-flutter) |

The compiler picks the flavor from the file extension, the first-line marker, or `--flavor default|ml|python|typescript|dart`. `osprey fmt` formats every flavor.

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

## Python flavor

Python flavor looks like typed Python: `def`, `lambda`, `match`, f-strings, comprehensions and PEP 484/695 annotations. Effects and handlers are decorated classes.

| | Python flavor | Python |
| --- | --- | --- |
| Run by | `osprey`, which builds a native binary | CPython, which interprets it |
| Types | Inferred and checked before the program runs | Checked at run time |
| Values | Immutable records; failure is a `Result` | Mutable objects; exceptions |
| Imports | Osprey modules, including ported packages | PyPI packages |

### Static types without type hints

Osprey infers every type, so you rarely write annotations. Every value must have exactly one type. This is valid Python, but Osprey rejects it because the list has no single element type:

```python
# osprey: flavor=python

row = [42, "Ada", 3.5]

print(f"{row[1]} scored {row[2]}")
```

{{ capture("/assets/images/guides/python-flavor-static-types.png", "The Playground compiling row = [42, \"Ada\", 3.5] in Python flavor: compilation fails because int, string and float do not unify.", "Valid Python, rejected before it runs: the list has no single element type.", 1440, 520) }}

Give each field its own type with a record. A class with annotated fields is a record:

```python
# osprey: flavor=python

class Row:
    id: int
    name: str
    score: float


row = Row(id=42, name="Ada", score=3.5)

print(f"{row.name} scored {row.score}")
```

### Records, Result and effects

```python
# osprey: flavor=python

@effect
class Log:
    def write(message: str) -> None: ...


@handler(Log)
class console:
    def write(message):
        print(f"log: {message}")


class Account:
    owner: str
    balance: int


def withdraw(account, amount):
    perform(Log.write(f"{account.owner} withdraws {amount}"))
    if amount > account.balance:
        return Error(message=f"{account.owner} has only {account.balance}")
    else:
        return Success(value=update(account, balance=account.balance - amount))


def report(result):
    match result:
        case Success(value=value):
            return f"{value.owner} now has {value.balance}"
        case Error(message=message):
            return f"declined: {message}"


def main():
    alice = Account(owner="Alice", balance=100)
    with console:
        print(orDefault(attempt(lambda: f"{report(withdraw(alice, 30))}\n{report(withdraw(alice, 300))}"), "overflow"))
```

```text
log: Alice withdraws 30
log: Alice withdraws 300
Alice now has 70
declined: Alice has only 100
```

- `update(record, field=value)` returns a changed copy; records never change in place.
- Failure is a `Result` you `match` on. There are no exceptions.
- `@effect` declares operations, `perform(...)` asks for one, and `@handler(E)` answers it. `with console:` installs the handler. The compiler rejects a program that performs an operation no handler answers.
- Integer `+`, `-` and `*` can overflow, so they perform the built-in `Arith` effect. `attempt` turns a fault into a `Result`; the [arithmetic policy](/docs/for-ai/#arithmetic-policy) lists the options.

### What Python flavor rejects

- `while`, `break`, `continue`, `try`/`except`, `raise`, `async`/`await` and `yield`. Use `for`, comprehensions, recursion, `Result` and fibers.
- Inheritance, `__init__`, `self` and methods. A class is a record, a union (`@union`), an effect or a handler.
- Arbitrary precision. Integers are 64-bit; floats are 64-bit IEEE.
- Truthiness. Only booleans can be conditions.

### Python packages

Ports keep the original module, function and argument names. Each port's tests compare its results with the real library running under CPython, and its README lists what it covers.

- **Arrays and maths:** [`@osprey/numpy`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/numpy) (float64 only), [`@osprey/scipy`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/scipy), [`@osprey/einops`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/einops)
- **Machine learning:** [`@osprey/torch`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/torch), [`@osprey/sklearn`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/sklearn), [`@osprey/micrograd`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/micrograd), [`@osprey/flash_attn`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/flash_attn), [`@osprey/faiss`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/faiss)
- **Language models:** [`@osprey/transformers`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/transformers), [`@osprey/tokenizers`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/tokenizers), [`@osprey/tiktoken`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/tiktoken), [`@osprey/safetensors`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/safetensors), [`@osprey/gguf`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/gguf), [`@osprey/sacrebleu`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/sacrebleu), [`@osprey/rouge_score`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/rouge_score)
- **Apps and agents:** [`@osprey/fastapi`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/fastapi), [`@osprey/pydantic_ai`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/pydantic_ai), [`@osprey/jinja2`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/jinja2), [`@osprey/re`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/re)

```python
from numpy import Array, Errors, Host
from faiss import Flat, Normalize
```

For a library that has no port, call CPython through [Python interop](/docs/python/interop/).

### Local LLMs

Osprey's language-model work is written in Python flavor: [GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2/python) runs from published Hugging Face weights, and a handler picks CPU or GPU ([AI and machine learning](/docs/apps/#ai-and-machine-learning)). A Qwen3.8-27B model and an Ollama-compatible server on [`@osprey/transformers`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/transformers) are in progress; the [local coding model plan](https://github.com/Nimblesite/osprey-ai/blob/main/docs/plans/local-coding-model.md) tracks them.

## TypeScript flavor

TypeScript flavor looks like TypeScript: functions, arrow functions, interfaces, unions tagged by `kind`, template literals, object spread, `xs.map`/`filter`/`reduce`, `for … of` and ES modules. Effects use `perform<Log>().write(…)` and `handle<Log>({ … }, () => …)`.

| | TypeScript flavor | TypeScript |
| --- | --- | --- |
| Run by | `osprey`, which builds a native binary | Node.js or a browser |
| Types | Inferred and checked by Osprey | Checked by `tsc`, erased at run time |
| Unannotated parameter | Inferred | `any` |
| Values | Immutable records; failure is a `Result` | Mutable objects; exceptions |
| `null`, `Promise`, Node.js API | Not available | Available |
| Imports | Osprey modules, including ported packages | npm packages |

Not built yet: classes, exceptions, `async`/`await`, and object literals with no declared type that are later used as records ([issue 405](https://github.com/Nimblesite/osprey/issues/405)). `tsc` can lint the same files, but the compiler never runs it.

Its first port is [`@osprey/express`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/express), Express 5 in TypeScript flavor. The Express README example compiles unchanged. [Express on Osprey](/docs/tutorials/express-typescript/) serves it natively and measures it against Express on Node.js.

## Dart flavor

Dart flavor is Dart 3 syntax compiled by Osprey. There is no Dart VM, no `pub` and no garbage-collected Dart heap: a `.dart` file becomes the same syntax tree every other flavor becomes, then the same native binary. It exists so Flutter code can run on Osprey; the Flutter port is [Osprey Flutter](https://github.com/Nimblesite/osprey-flutter).

```dart
// osprey: flavor=dart
class Counter {
  int _count = 0;
  int get count => _count;
  set count(int value) {
    _count = value;
  }
}

void main() {
  final counter = Counter();
  counter.count = counter.count + 2;
  print(counter.count); // 2
}
```

### How Dart becomes Osprey

Osprey has no objects, no mutation and no exceptions. Each Dart feature is rewritten into something Osprey does have:

| You write in Dart | Osprey compiles it as |
| --- | --- |
| A class with only `final` fields | A record. Each method is a plain function whose first parameter is `this` |
| A class whose fields change (a setter, `_count++`, `list[i] = v`) | A numbered slot in a store. The object is the slot's number; an effect handler holds the fields |
| A static field or top-level variable that changes | One cell held by an effect handler |
| `sealed class` and its subclasses | One union type; `switch` must cover every case |
| `abstract class` with subclasses | One record holding the fields and a closure per method, so a call picks the subclass's method |
| A class of only `static` members | A module |
| `enum` | A union of plain cases |
| A getter, setter or named constructor | The functions `Class_name`, `Class_set_name` and `Class_ctorName` |
| `T?` and `null` | `Option<T>`: `Some` or `None` |
| `throw` and `try`/`catch` | The `DartThrow` effect and a handler for it |
| `State<W>` and `setState` | An effect that holds the state's fields between builds |
| `async`, `await`, `Future<T>` | Dropped: the call has finished when it returns |
| `int` `+ - *` | Wrapping arithmetic, as in Dart |

### Calling Dart from another flavor

A Dart library is an Osprey module: `import flutter::Widgets`, then `Widgets::build (…)`. Two effects reach the caller:

- **`DartThrow`.** Dart code that can throw needs `handle dart_core::Errors::DartThrow` around it.
- **Stores.** Dart objects that change live in stores. A `main` runs under every store automatically. Any other function the host calls, such as a C export, wraps its work in `dartRun`:

```osprey-ml
frame (tab : int) = dartRun (\() => Widgets::pickTab tab)
```

### What Dart flavor does not do yet

The supported surface is listed, rule by rule, in the [Dart flavor specification](/spec/0057-dartflavorsyntax/). Open gaps are tracked as [Dart flavor issues](https://github.com/Nimblesite/osprey/issues?q=is%3Aissue+is%3Aopen+%22Dart+flavor%22).

## Converting between flavors

A converter is planned: it will print a file in another flavor and refuse to write unless the result parses back to the same program. Until then, moving a file between flavors is a manual rewrite.

## Specifications

- [Language flavors](/spec/0023-languageflavors/): how every flavor lowers into the shared syntax tree.
- [ML](/spec/0024-mlflavorsyntax/), [Python](/spec/0041-pythonflavorsyntax/), [TypeScript](/spec/0054-typescriptflavorsyntax/) and [Dart](/spec/0057-dartflavorsyntax/) syntax.
- [Error handling](/docs/error-handling/): `Result`, `Error` and `try`.
- [Osprey for AI agents](/docs/for-ai/): directives, commands and rejected constructs for coding agents.
