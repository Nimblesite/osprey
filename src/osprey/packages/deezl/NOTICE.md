# Deezl: licensing and acknowledgement

Deezl is provided under the [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia. It is original Osprey code. No third-party source code or data is included, and every program and data file under `tests/` was written for it.

It rests on published work:

- **Reading a program:** Jay Earley, *An Efficient Context-Free Parsing Algorithm* (CACM 1970); John Aycock and R. Nigel Horspool, *Practical Earley Parsing* (The Computer Journal, 2002).
- **Emoji regular expressions:** Janusz A. Brzozowski, *Derivatives of Regular Expressions* (JACM 1964).

Some languages here were designed by others. Their definitions follow the public descriptions of the languages:

- `dot`: the DOT language of [Graphviz](https://graphviz.org/doc/info/lang.html).
- `pgn`: Portable Game Notation, by Steven J. Edwards (1994).

Tests ask other programs for the right answer. None of them is included or needed to run the suite, except jq: [Graphviz](https://graphviz.org) (`gvpr`), [python-chess](https://github.com/niklasf/python-chess), [SWI-Prolog](https://www.swi-prolog.org) and [jq](https://jqlang.org).
