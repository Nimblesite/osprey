# Deezl

Define a language in Osprey, and get a compiler from that language to Osprey.

A definition is one Osprey list with three kinds of lines. **Grammar** says what the language looks like. **Logic** works out what a program means and refuses what makes no sense. Beside each form of the grammar stands the **Osprey** it becomes. There is no second language to learn: every line is an ordinary Osprey value.

```osprey
greeting = [
    is program "all" [some statement] "{statement}",
    is statement "hello" ["greet", name] "print \"Hello, {name}!\"",
    refuse "{name} is greeted twice." [a "hello" ["name", "line", "node one"], a "hello" ["name", "node two", "line m"], below "m" "line"]]
```

## The languages

| Definition | What it reads | What comes out | Right answers come from |
|---|---|---|---|
| `kitchen` | recipes | what each dish costs | worked out by hand |
| `emoji` | regular expressions written in emojis | a matcher | `grep` |
| `report` | categories, budgets and a story | a report page from bank CSV files | worked out by hand |
| `reshape` | which columns to take out of JSON | a JSON to JSON program | jq, on every run |
| `logic` | facts, rules and questions | a search for the answers | SWI-Prolog |
| `dot` | Graphviz graphs | a drawing (SVG) | Graphviz's own reader |
| `pgn` | chess games | each game played by the rules | python-chess |

A language is `languages/<name>.deezl`. What every program of the language needs at run time, such as the rules of chess, is in `<name>.support.ospml`.

## Run it

`make _test_deezl` builds every language and runs every case under both memory managers; `make _test_deezl ONLY=pgn` runs one language. A case is a folder in `tests/<language>/` with a `program`, the data it reads, and the `expected` output. `scripts/tests/deezl.sh` says how it works.

A case's `expected` is checked against the program in the last column before it is committed: `tests/dot/oracle.sh`, `tests/pgn/oracle.py`, and `oracle.jq` in a `reshape` case.

## The library

`src/` holds the library in the order it is read: the model, tokens, the grammar, logic, the reader, the tree, the writer, the words of a definition, and languages that go by indentation. The parts are joined with a definition into one program, so a definition must not use a name of the library for something of its own; the test script checks that.

- Any context-free grammar works, left recursion included. A program that reads two ways is refused, with both readings.
- Rules run until nothing new appears. A refusal shows its reasons.
- `{x}` in a text is a part of the form, written by that part's own line. `{x quoted}` writes an Osprey string, `{x id}` a name of its own, `{x @mode}` the part's line for that mode, and `{x:, }` puts a comma between many.

## Known gaps

- Bytes that are no UTF-8 are read as Latin-1.
- HTML-like labels of `dot` are read, and drawn as plain text.
- `logic` has no tabling and no number constraints yet, and rules that change while running are not finished.
