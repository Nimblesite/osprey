# Clojure

Ordinary Clojure programs, compiled to native code by the [Clojure flavor](../../../../docs/specs/language/0061-ClojureFlavorSyntax.md). There are no type annotations and no JVM.

```bash
osprey src/osprey/examples/clojure/life.clj --run
```

| Program | What it shows |
|---|---|
| [`life.clj`](life.clj) | Conway's Game of Life on an endless board, a set of living cells |
| [`describe.clj`](describe.clj) | A walk over nested data that asks each value what it is: `map?`, `vector?`, `list?`, `set?`, `string?`, `keyword?` and friends |
| [`ledger.clj`](ledger.clj) | A bank ledger: `update-in`, `ex-info`, `try` and `catch` |
| [`calc.clj`](calc.clj) | A calculator: text to tokens to nested data to a number |

Each `.expectedoutput` was written by Clojure 1.12.0, not by Osprey (`clojure -M life.clj > life.expectedoutput`). `cargo test -p osprey-cli --test clojure_flavor` runs every program under garbage collection and reference counting and compares each byte.
