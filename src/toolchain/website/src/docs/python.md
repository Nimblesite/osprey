---
mlTwins: manual
layout: page
title: "Python on Osprey: Python syntax, native code and Python interop"
description: "Write Osprey in Python syntax and compile it to native code, call NumPy, PyTorch or any Python library from Osprey, or call Osprey from Python."
permalink: /docs/python/
tags: [flavors, python, interop, python-interop, python-ffi, numpy, pytorch, machine-learning]
---

{% from "native-capture.njk" import capture %}

There are three ways to use Python with Osprey:

1. **[Write Osprey in Python syntax](#python-flavor).** Python flavor compiles to a native binary, with [ports of NumPy, PyTorch, Transformers and more](#python-packages).
2. **[Call Python from Osprey](#call-python-from-osprey-embed-a-python-library).** Use any Python library through CPython.
3. **[Call Osprey from Python](#call-osprey-from-python-native-speed-no-c-extension).** Compile Osprey to a native library and `import osprey`, without writing C.

## Python flavor

Python flavor looks like typed Python: `def`, `lambda`, `match`, f-strings, comprehensions and type annotations. With `# osprey: flavor=python` at the top, this file prints the same three lines under `python3` and `osprey --run`:

```python
# osprey: flavor=python

def label(score):
    match score:
        case 0:
            return "none"
        case _:
            return "high" if score > 50 else "low"


def report(name, score):
    return f"{name}: {score} is {label(score)}"


print(f"{report("alice", 0)}\n{report("bob", 12)}\n{report("carol", 80)}")
```

```text
alice: 0 is none
bob: 12 is low
carol: 80 is high
```

{{ capture("/assets/images/guides/python-hello.png", "Python-flavor source compiled and executed by Osprey · a greeting appears in the output.", "Python-flavor source compiled and executed by Osprey · a greeting appears in the output.", 1440, 920) }}

It is still Osprey, not CPython:

| | Python flavor | Python |
| --- | --- | --- |
| Run by | `osprey`, which builds a native binary | CPython, which interprets it |
| Types | Inferred and checked before the program runs | Checked at run time |
| Values | Immutable records; failure is a `Result` | Mutable objects; exceptions |
| Imports | Osprey modules, including ported packages | PyPI packages |

In a project, list the files under `python_sources` in `osprey.toml`.

## Static types without type hints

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

## Records, Result and effects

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

## What Python flavor rejects

- `while`, `break`, `continue`, `try`/`except`, `raise`, `async`/`await` and `yield`. Use `for`, comprehensions, recursion, `Result` and fibers.
- Inheritance, `__init__`, `self` and methods. A class is a record, a union (`@union`), an effect or a handler.
- Arbitrary precision. Integers are 64-bit; floats are 64-bit IEEE.
- Truthiness. Only booleans can be conditions.

## Python packages

Ports keep the original module, function and argument names. Each port's tests compare its results with the real library running under CPython, and its README lists what it covers.

- **Arrays and maths:** [`@osprey/numpy`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/numpy) (float64 only), [`@osprey/scipy`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/scipy), [`@osprey/einops`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/einops)
- **Machine learning:** [`@osprey/torch`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/torch), [`@osprey/sklearn`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/sklearn), [`@osprey/micrograd`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/micrograd), [`@osprey/flash_attn`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/flash_attn), [`@osprey/faiss`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/faiss)
- **Language models:** [`@osprey/transformers`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/transformers), [`@osprey/tokenizers`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/tokenizers), [`@osprey/tiktoken`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/tiktoken), [`@osprey/safetensors`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/safetensors), [`@osprey/gguf`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/gguf), [`@osprey/sacrebleu`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/sacrebleu), [`@osprey/rouge_score`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/rouge_score)
- **Apps and agents:** [`@osprey/fastapi`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/fastapi), [`@osprey/pydantic_ai`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/pydantic_ai), [`@osprey/jinja2`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/jinja2), [`@osprey/re`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/re)

```python
from numpy import Array, Errors, Host
from faiss import Flat, Normalize
```

For a library that has no port, [call CPython](#call-python-from-osprey-embed-a-python-library).

## Local LLMs

Osprey's language-model work is written in Python flavor: [GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2/python) runs from published Hugging Face weights, and a handler picks CPU or GPU ([AI and machine learning](/docs/apps/#ai-and-machine-learning)). A Qwen3.8-27B model and an Ollama-compatible server on [`@osprey/transformers`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/transformers) are in progress; the [local coding model plan](https://github.com/Nimblesite/osprey-ai/blob/main/docs/plans/local-coding-model.md) tracks them.

## Call Python from Osprey (embed a Python library)

Python is a capability, so it is an effect. Code performs `Python.call(module, function, jsonArgs)`; the `live` handler sends it to CPython, and a test handler answers without Python:

```osprey
{{ pythonInterop.osprey | safe }}
```

`squareRootText` runs `squareRoot` under `live`; `mockedSquareRoot` runs it under `fake`, a [test double](/docs/effects/#test-doubles-are-just-handlers). Python exceptions come back as `Error` values. The program runs inside a Python process, started as shown next.

## Call Osprey from Python (native speed, no C extension)

Compile Osprey into a native library (`.so` on Linux):

```sh
python3 -m pip install -e src/toolchain/python
osprey src/osprey/examples/python/interop.osp --compile --target=python --memory=arc -o interop.dylib
```

Then load it from Python:

```python
import osprey

library = osprey.load("./interop.dylib")
print(library.squareRootText(81.0))
print(library.mockedSquareRoot())
```

```text
9.0
test answer
```

Calls flow both ways: `squareRootText` calls `math.sqrt` back in the same process. `osprey.build` compiles and loads in one step; `python3 -m osprey` runs a file.

The Python-flavor version uses typed `@extern` signatures:

```python
{{ pythonInterop.flavor | safe }}
```

## Real use: an ML data pipeline

In [LLM dataset audit](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/python/osprey/dataset_audit/README.md), Python loads datasets and tokenizers and native Osprey decides the policy for every record. It has run on all 15,011 Dolly records with the GPT-2 tokenizer.

## Speed: in Codon's range

Codon also compiles Python-like code natively. On the [benchmarks](/benchmarks/), Osprey with ARC takes 0.85× Codon's time (geometric mean) and is faster on 15 of 24 programs. The other nine take up to 1.6× as long.

## Limits

- Linux and macOS today; Windows coming soon. Exported functions take and return scalars, strings and JSON text.
- One loading thread, the GIL is held, and the library uses ARC.
- Objects from CPython libraries stay in Python, as handles from `library.keep(obj)` that you `release(id)`. The [ported packages](#python-packages), including `@osprey/torch` and `@osprey/transformers`, are pure Osprey and never cross this bridge.
- These calls cross Osprey's C memory-safety boundary.

The [Python interop specification](/spec/0042-pythoninterop/) defines the exact protocol. Run the integration tests with `cargo test --manifest-path src/toolchain/Cargo.toml -p osprey-cli --test python_interop`.

See the [Python flavor specification](/spec/0041-pythonflavorsyntax/).
