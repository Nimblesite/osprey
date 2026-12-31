# Plan: what the Deezl languages still get wrong

Spec: [Deezl](../../specs/tooling/Deezl.md). Code: [`src/osprey/packages/deezl`](../../../src/osprey/packages/deezl/README.md).

**Low priority.** The library that turns a definition into a compiler has no known bug. These are gaps in single languages, each against the tool its answers come from. An item is ticked when the case is in `tests/<language>` with that tool's own answer.

- [ ] **`jq`** ([#999](https://github.com/Nimblesite/osprey/issues/999)): `gamma` and its family, `env`, `builtins`, `input_line_number`, modules, `debug` and `stderr` messages, `halt_error`'s new line, exit statuses, local time, the last digit of `cbrt`, the length at which a repeated text is refused.
- [ ] **`beancount`** ([#1000](https://github.com/Nimblesite/osprey/issues/1000)): the 28th digit where an account has pads, `include`, plugins in Python.
- [ ] **`smiles`** ([#1001](https://github.com/Nimblesite/osprey/issues/1001)): six bonds to aluminium, silicon or beryllium are accepted, marks for left and right are not checked, isotopes beyond 29.
- [ ] **New programs for `abc`, `beancount`, `qasm` and `jq`**: the scripts that made them, and asked abc2midi, Beancount, Qiskit and jq, were in CPython and are at commit `7c31adc6` in `src/osprey/packages/deezl/tests/<language>`: `oracle.py`, `seeded/generate`, and `programs.py` for `jq`. Port them to Osprey's Python flavor, and run them in `[DEEZL-SEEDED]` again. Until then these four languages meet only the programs whose answers are recorded.
- [ ] **The others** ([#1002](https://github.com/Nimblesite/osprey/issues/1002)): `knitting` repeats, `calculus` exponents, `dot` HTML-like labels, `abc` ornaments, `qasm` beyond 20 qubits, `logic` tabling and number constraints, and a fast reader for languages with rules of logic.
- [ ] **Eight test scripts** still to port to Osprey. ❌ Run `5d-chess-js` before the owner has decided about it.
