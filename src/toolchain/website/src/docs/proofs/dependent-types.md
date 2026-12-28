---
layout: page
title: Dependent types and type disciplines in Osprey
description: "Choose a stricter type discipline for one Osprey module: bound integer ranges, or state rules as theorems Osprey's kernel checks, while the rest of the program keeps Hindley-Milner inference."
permalink: /docs/proofs/dependent-types/
---

An ordinary type says what kind of value you have: an `int`, a `string`, a list. A **dependent type** can also say something about the value itself: "an int between 0 and 100", "a list of length 3", "evidence that every admin may read". The checker then refuses any program that breaks the fact.

Osprey keeps everyday code on Hindley-Milner inference, so you never write these types by default. When one module needs a stronger guarantee, you give that module a **type discipline**: a header line that hands the module to a different checker. The module still compiles to ordinary Osprey, and the rest of the program calls it through plain inferred types.

```ospml
// osprey: types=bounded
```

The header works in every flavor, behind that flavor's own comment marker: `# osprey: types=bounded` in a Python file, `// osprey: types=bounded` in TypeScript. `bounded` reads its `@bound` lines the same way.

Two disciplines ship today, each as an Osprey package you add to `osprey.toml`:

| Discipline | What you write | What it checks |
| --- | --- | --- |
| `bounded` | `// @bound x in lo..hi` comments | every call inside the module keeps that argument inside its range |
| `dependent` | Lean-style `theorem` declarations | Osprey's proof kernel accepts each theorem's proof |

## Example 1: ranges that the checker enforces

A percentage only makes sense between 0 and 100. With `bounded`, you say so once and every call inside the module is checked. Calls from other modules [are checked too](/docs/guarantees/).

```ospml
// osprey: types=bounded

namespace roundtrip

module Percent
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    // @bound total in 0..100000
    export half total = scale (50, total)

    export quarter total = scale (25, total)
```

```toml
[dependencies]
"@osprey/bounded" = { path = "../bounded" }
```

`half 200` prints `100` and `quarter 200` prints `50`. Change `quarter` to call `scale (150, total)` and the build stops before anything runs:

```text
percent.ospml:16:27: bounded/out-of-range: argument `p` to `scale` is in [150, 150], outside [0, 100]
```

## Example 2: rules as theorems

An access policy says an editor may read, and every admin is an editor, so every admin may read. With `dependent`, you write those rules as theorems, and Osprey's own [proof kernel](/docs/proofs/) checks them when the module compiles.

```ospml
// osprey: types=dependent

namespace roundtrip

module Access
    theorem editor_reads (Editor Reader : Prop) (read : Editor → Reader) (e : Editor) : Reader := read e
    theorem admin_reads (Admin Editor Reader : Prop) (promote : Admin → Editor) (read : Editor → Reader) : Admin → Reader := fun (a : Admin) => read (promote a)

    export canRead role = role == "admin" || role == "editor" || role == "viewer"
    export grantVia (promote, read, who) = read (promote who)
```

The theorems are erased from the compiled module. An ordinary module that imports `Access` sees only the inferred signatures:

```text
canRead : (string) -> bool
grantVia<t0, t1, t2> : ((t0) -> t1, (t1) -> t2, t0) -> t2
```

The program prints `admin true, guest false, via editor ada as editor reads`. Swap `read` and `promote` in `admin_reads` and the kernel refuses the proof:

```text
access.ospml:11:5: dependent/kernel: type mismatch: `a` has type `Admin` but `Editor` was expected
```

### Checked add, as examples

The same project has a second module, `sums.ospml`. It reads a library of Lean definitions that the kernel checks first, defines checked 64-bit addition from them with `def`, and states eight pairs as theorems, such as "the largest number plus one faults". The kernel computes each one. The program's second line is `largest 9223372036854775807`.

Those eight pairs are examples, not a proof: nothing here says the definition is right for every pair, and the compiler's own checked add is not generated from it yet.

## What is checked today

- The kernel proves the theorems. It does not yet prove that `canRead` follows them: no Osprey function's type mentions a value yet. Connecting the two is the next step in the [dependent types specification](/spec/0049-dependenttypesandproofs/).
- `bounded` uses interval arithmetic on literals, bounded parameters, `+`, `-` and `*`. An argument to a bounded parameter that it cannot bound is rejected as `bounded/unknown`, never assumed safe.
- Both examples, and the versions the checker must reject, run in CI under `make test`. Their full source is in [`src/osprey/examples/disciplines/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/disciplines).

## Next

- [Guarantees](/docs/guarantees/): ranges on functions and effects, what `bounded` enforces today, and how it relates to tests.
- [Formal verification](/docs/proofs/formal-verification/): what proofs about compiled code look like in Osprey.
- [Proofs, the Workbench and Mathlib](/docs/proofs/): the films, the proof kernel and the Lean library port.
