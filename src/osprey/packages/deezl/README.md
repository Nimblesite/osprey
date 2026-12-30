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
| `smiles` | molecules in SMILES | formula, weight and rings, or why there is no such molecule | RDKit |
| `qasm` | quantum circuits in OpenQASM 2 | the exact chance of every result, or why there is no such circuit | Qiskit |
| `abc` | tunes in ABC notation | every note with its start and length, and MIDI files | abc2midi, and the ABC standard where they differ |
| `beancount` | bookkeeping in Beancount | what every account holds, lot by lot, and every mistake with its line | Beancount |
| `jq` | jq programs | what the program makes of any JSON, byte for byte as jq prints it | jq |
| `plants` | L-systems | a drawing (SVG) | a second program that follows the book |
| `railway` | tracks, points, routes and requests | a controller that never sets two clashing routes | a second program, working from the track sections |
| `contracts` | who owes what to whom, by when | what is met, missed, cancelled and owed, with the clause | a second program that follows the written rules |
| `calculus` | a formula in x and a point | the slope there, by symbolic rules | SymPy |
| `cells` | Game of Life patterns, any rule | each generation | a second program |
| `knitting` | knitting patterns | the stitches row by row, with their count | a second program |
| `drums` | a drum machine's patterns and song | the sound, sample by sample | a second program, playing the same formulas |
| `brainfuck` | Brainfuck | the same program in Osprey | an ordinary interpreter |

A language is `languages/<name>.deezl`. What every program of the language needs at run time, such as the rules of chess, is in `<name>.support.ospml`, and in numbered parts behind it when it is long.

- `jq` needs its input behind it: `osprey ... -o jq` and then `./jq program.jq -c < data.json`, with jq's own flags `-c -r -n -s --arg --argjson`.

## Run it

`make _test_deezl` builds every language and runs every case under both memory managers; `make _test_deezl ONLY=pgn` runs one language. A case is a folder in `tests/<language>/` with a `program`, the data it reads, and the `expected` output. `scripts/tests/deezl.sh` says how it works.

A case's `expected` is checked against the source in the last column before it is committed: `tests/dot/oracle.sh`, `tests/pgn/oracle.py`, `tests/smiles/oracle.py`, `oracle.jq` in a `reshape` case, and the programs in `tests/<language>/seeded/`. For `qasm`, `abc`, `beancount` and `jq` the answers come from Qiskit, abc2midi, Beancount and jq 1.7.1. The scripts that asked them are [on their way to Osprey](../../../../docs/plans/tooling/deezl-languages.md); the answers are here and every run compares with them.

Languages with a `tests/<language>/seeded` folder also meet programs that nobody has seen: `make _test_deezl SEED=77 COUNT=200 ONLY=railway` writes 200 railways, a part of them damaged, works out the right answers without Deezl, and compares. A failure names the seed's case and its length. The rules for both kinds of test are in [the specification](../../../../docs/specs/tooling/Deezl.md).

`tests/jq` also holds 4,770 small programs with the answer of jq 1.7.1, among them jq's own tests. `tests/jq/batch.py` runs them, and `tests/jq/gaps.json` lists the 41 that differ and why. One that no longer differs fails the run until it leaves the list.

## The library

`src/` holds the library in the order it is read: the model, tokens, the grammar, logic, the reader, the tree, the writer, the words of a definition, and languages that go by indentation. The parts are joined with a definition into one program, so a definition must not use a name of the library for something of its own; the test script checks that.

- Any context-free grammar works, left recursion included. A program that reads two ways is refused, with both readings.
- Rules run until nothing new appears. A refusal shows its reasons.
- `infix`, `infixRight`, `infixOnce` (`a < b < c` is refused) and `infixAlike` (`+` and `-` side by side) give operators their rank: what stands earlier binds tighter. Forms that start with their own value, such as `x.name`, `x[1]` and `x?`, follow each other in any order when they stand together.
- `resumed` is a token that goes on where a program inside a text has ended: `"a \(1 + 2) b"`.
- `{x}` in a text is a part of the form, written by that part's own line. `{x quoted}` writes an Osprey string, `{x length}` how many characters or items `x` has, `{x id}` a name of its own, `{x @mode}` the part's line for that mode, and `{x:, }` puts a comma between many.

## A reader of its own

A language without rules of logic can have a reader that does nothing but read that language, as fast as Graphviz's own reader, which is C:

```sh
cd src/osprey/packages/deezl
{ cat src/[1-9]-*.part src/reader/[1-9]-*.part languages/dot.deezl; echo 'print (readerFor dot)'; } > /tmp/dot.ospml
osprey /tmp/dot.ospml --run --quiet > /tmp/tables
cat languages/dot.support.ospml /tmp/tables src/reader/driver.part > /tmp/dot-reader.ospml
osprey /tmp/dot-reader.ospml --compile --quiet -o /tmp/dot-reader
/tmp/dot-reader graph.gv > graph.svg
```

`src/reader/` holds the part that writes it. When a definition cannot have one, `readerFor` says why. [How it works](../../../../docs/specs/tooling/Deezl.md#a-reader-for-one-language--deezl-reader).

## Known gaps

[The plan](../../../../docs/plans/tooling/deezl-languages.md) lists them with their issues.

- `knitting` has no "repeat rows 1 to 4" yet; the rows are written out.
- `calculus` differentiates powers with a constant exponent only.
- Bytes that are no UTF-8 are read as Latin-1.
- HTML-like labels of `dot` are read, and drawn as plain text. Names follow Graphviz 13 and later, where `<b>` and `b` are two nodes.
- The general reader is slow: seconds for a program of 10,000 lines. `dot`, `smiles`, `qasm`, `abc`, `beancount` and `jq` have readers of their own, which take milliseconds; the other languages keep the general reader for now, because they have rules of logic or a word that can mean two things.
- `qasm` works out circuits of up to 20 qubits, and knows the gates of `qelib1.inc` without reading the file.
- `abc` knows the grace notes, trills, rolls, staccato and held notes, and passes over other ornaments, lyrics and macros. It gives a chord the length of its first note, multiplies the lengths inside and outside its brackets, and counts tuplets as section 4 of the ABC standard 2.1 does; abc2midi differs there.
- `beancount` reads one file: it names an `include` and a plugin written in Python, and does not follow them. It counts to 28 digits as Beancount does, but it adds the pads last, so a fraction that never ends can differ from Beancount in its last digit where an account has pads. A money of one letter needs no space behind it. In 1,600 seeded ledgers 1,594 come out as Beancount says.
- `jq` has no modules (`import`, `include`), no `$ENV`, `env`, `input_line_number`, `builtins`, or `gamma`, and `localtime` is UTC. `debug` and `stderr` print nothing, `halt_error` ends with a new line, and it always ends with status 0. A text cannot hold the letter with number 0.
- `smiles` does not check marks for left and right (`@`, `/`), knows the mass of 29 isotopes, and accepts six bonds to aluminium, silicon or beryllium, which RDKit refuses.
- `logic` has no tabling and no number constraints yet, and rules that change while running are not finished.
