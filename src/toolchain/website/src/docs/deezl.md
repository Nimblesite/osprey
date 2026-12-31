---
layout: page
title: "Deezl: define a language, get a compiler to Osprey"
description: "Define a small language as one Osprey list and get a compiler from it to Osprey. 20 examples, from jq and Graphviz to chess games and quantum circuits."
permalink: /docs/deezl/
tags: [deezl, dsl, compiler, parser, language]
---

Deezl turns the description of a language into a compiler from that language to Osprey. The description is one ordinary Osprey list with three kinds of lines:

1. **Grammar**: what the language looks like.
2. **Logic** (optional): what makes no sense and must be refused.
3. **Osprey**: what each form of the grammar becomes.

## A whole language

Save this as `greeting.deezl`:

```ospml
statement = syntax "statement"

greeting = [
    is program "all" [some statement] "{statement:\n}",
    is statement "hello" ["greet", name] "print \"Hello, {name}!\"",
    refuse "{name} is greeted twice." [a "hello" ["name", "line", "node one"], a "hello" ["name", "node two", "line m"], below "m" "line"]]
```

`is` gives a form its name, its parts and the Osprey it becomes. `refuse` gives a sentence and the facts that lead to it: here, two greetings of the same name on different lines.

## Build it and use it

Deezl is a set of source files in the Osprey repository, not a package yet. Join them with your definition and [compile the result](/docs/installation/):

```sh
git clone --depth 1 https://github.com/Nimblesite/osprey
D=osprey/src/osprey/packages/deezl
{ cat $D/src/[1-9]-*.part greeting.deezl $D/src/main.part
  echo 'print (deezl (greeting, readLines []))'; } > greeting.ospml
osprey greeting.ospml --compile -o greeting
```

`greeting` is now a compiler. Give it a program and it writes Osprey:

```sh
printf 'greet Ada\ngreet Alan\n' | ./greeting > hello.ospml
osprey hello.ospml --run --quiet
```

```text
Hello, Ada!
Hello, Alan!
```

A mistake gets a sentence with its line. For a third line `greet Ada`:

```text
Line 3: Ada is greeted twice.
  greet Ada (line 3)
  greet Ada (line 1)
```

For `wave Alan` on line 2:

```text
Line 2, column 1: I found `wave`, but after `Ada` on line 1 the language wants `greet`.
```

## Languages that come with it

Each is one definition in [`languages/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/deezl/languages). The expected output of its tests comes from the source in the last column, never from Deezl.

| Language | What you get | Checked against |
|---|---|---|
| `jq` | the program's answer for any JSON | jq 1.7.1 |
| `dot` | Graphviz graphs drawn as SVG | Graphviz |
| `pgn` | chess games played by the rules | python-chess |
| `qasm` | the chance of every result of a quantum circuit | Qiskit |
| `beancount` | what every account holds, and every mistake | Beancount |
| `smiles` | formula, weight and rings of a molecule | RDKit |
| `abc` | tunes as notes and MIDI files | abc2midi, the ABC standard |
| `logic` | answers from facts and rules | SWI-Prolog |
| `calculus` | the slope of a formula at a point | SymPy |
| `reshape` | a JSON to JSON program | jq |
| `emoji` | regular expressions written in emojis | grep |
| `brainfuck` | the same program in Osprey | an ordinary interpreter |
| `railway`, `contracts`, `plants`, `cells`, `knitting`, `drums` | signals, agreements, L-systems, Game of Life, patterns, beats | a second program that shares no code |
| `kitchen`, `report` | recipe costs, a page from bank files | worked out by hand |

## Faster readers

Deezl's general reader accepts any context-free grammar, and takes seconds for 10,000 lines. A language without logic lines can also get a reader of its own, which takes milliseconds: `readerFor` writes it, or says why it cannot. [The README](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/deezl#a-reader-of-its-own) shows how.

## Limits

- Deezl is checked by tests only.
- The languages do not cover everything their originals do. The `jq` one has no modules, for example. [Known gaps](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/deezl#known-gaps) lists them.

See also [the specification](https://github.com/Nimblesite/osprey/blob/main/docs/specs/tooling/Deezl.md) and [the ML flavor](/docs/flavors/), which definitions are written in.
