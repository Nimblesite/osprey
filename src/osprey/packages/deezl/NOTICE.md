# Deezl: licensing and acknowledgement

Deezl is provided under the [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia. It is original Osprey code. No third-party source code is included. Every program and data file under `tests/` was written for it, except `tests/smiles/nci-sample/program`: the first 120 molecules of the open database of the US National Cancer Institute's Developmental Therapeutics Program, a work of the US government, in the copy that comes with RDKit. Five circuits are unchanged from the tests of [Qiskit](https://github.com/Qiskit/qiskit) 2.6.3, Copyright IBM, under the [Apache License 2.0](tests/qasm/LICENSE-qiskit.txt): `all_gates` (`tests/qasm/every-gate`), `random_n5_d5` (`random-gates`), `TestBasisTranslator_skip_target` (`swaps`), `entangled_registers` (`whole-registers`) and `move_measurements` (`many-looks`). Qiskit also wrote out `fourier-transform` and `grover`.

It rests on published work:

- **Reading a program:** Jay Earley, *An Efficient Context-Free Parsing Algorithm* (CACM 1970); John Aycock and R. Nigel Horspool, *Practical Earley Parsing* (The Computer Journal, 2002).
- **Emoji regular expressions:** Janusz A. Brzozowski, *Derivatives of Regular Expressions* (JACM 1964).

Some languages here were designed by others. Their definitions follow the public descriptions of the languages:

- `dot`: the DOT language of [Graphviz](https://graphviz.org/doc/info/lang.html).
- `pgn`: Portable Game Notation, by Steven J. Edwards (1994).
- `smiles`: SMILES, by David Weininger (1988), as the [OpenSMILES](http://opensmiles.org/opensmiles.html) community describes it. Atomic weights are IUPAC's standard atomic weights.
- `qasm`: OpenQASM 2, by Andrew W. Cross, Lev S. Bishop, John A. Smolin and Jay M. Gambetta, [Open Quantum Assembly Language](https://arxiv.org/abs/1707.03429) (2017). The gates have the names and meanings of its `qelib1.inc`.
- `abc`: ABC notation, by Chris Walshaw, after [version 2.1 of the standard](https://abcnotation.com/wiki/abc:standard:v2.1) (2011). James Allwright's and Seymour Shlien's abcMIDI is the referee in its tests; none of its code is here. The folk tunes of the [music21](https://github.com/cuthbertLab/music21) corpus were used to measure it, and none of them is included.
- `beancount`: the ledger language of [Beancount](https://github.com/beancount/beancount), by Martin Blais, after its [documentation](https://beancount.github.io/docs/beancount_language_syntax.html), its grammar and what the program itself answers. Beancount is under the GNU GPL version 2; none of its code is here. Ledgers from its own example maker were used to measure it, and none of them is included.
- `jq`: the language of [jq](https://github.com/jqlang/jq), by Stephen Dolan and its maintainers, after its [manual](https://jqlang.org/manual/v1.7/) and what jq 1.7.1 itself answers. The programs in `tests/jq/recorded/jq-own-tests.jsonl` are jq's own tests, from its source under the MIT licence (`tests/jq/recorded/LICENSE-jq`); the examples among them that come from its manual are under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The answers beside them were recorded again from jq 1.7.1.

Tests ask other programs for the right answer. None of them is included or needed to run the suite, except jq: [Graphviz](https://graphviz.org) (`gvpr`), [python-chess](https://github.com/niklasf/python-chess), [RDKit](https://www.rdkit.org), [Qiskit](https://www.ibm.com/quantum/qiskit), [Beancount](https://github.com/beancount/beancount), [SWI-Prolog](https://www.swi-prolog.org) and [jq](https://jqlang.org).
