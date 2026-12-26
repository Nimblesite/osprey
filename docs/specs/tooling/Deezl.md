# Deezl: languages that become Osprey

`src/osprey/packages/deezl` turns the definition of a language, written in Osprey, into a compiler from that language to Osprey. Its [README](../../../src/osprey/packages/deezl/README.md) shows how to write one. This page says what every definition can rely on, and how each is tested.

## The three steps — `[DEEZL-PIPELINE]`

A definition is one Osprey list. Its grammar reads a program, its rules work over what was read, and the text beside each form is the Osprey that the form becomes. All three are ordinary Osprey values: Osprey's syntax and its syntax tree know nothing of Deezl.

- Any context-free grammar is accepted, left recursion included. Reading a program costs time in step with its length, also for a sum of thousands of terms. A program that can be read two ways is refused with both readings.
- Rules run until nothing new appears. A definition whose rules could not end, or that mentions a part a form does not have, is refused before it reads a program.
- The Osprey that comes out compiles with warnings as errors.

## A reader for one language — `[DEEZL-READER]`

The library can read any grammar, and pays for that on every word. A definition can also become a reader of its own: an Osprey program that does nothing but read this one language, builds its values along the way and never holds the program as a tree. `readerFor definition` writes it, and the compiler of every language writes it when it is started with `--reader`.

Three conditions make this possible: the definition has no rules of logic, one word ahead always tells how to go on, and no two kinds of word can be the same text in the same place. When one of them fails, `readerFor` says which, starting with `The definition needs the general reader.`, and the language keeps the general reader.

- Words are cut out of the file's bytes by a table with one row for each place in a word (as Flex does), and the grammar is a second table, LALR(1) after DeRemer and Pennello (as Bison does). Both are worked out when the reader is written.
- Steps that always follow each other are joined into one when the reader is written.
- The table of words stops as soon as no word that is allowed in this place can still follow, so a long run of letters is read once.
- What a repeated part collects grows at the same cost for every piece, and becomes a list when a form reads it.
- `{line}` is the line of the form's first word, so a form that uses it must begin with a word of its own. A language that never asks for lines does not pay for them.
- The file is read in pieces of 64 KiB, and a piece grows for a word that is longer. Input that can be read only once, such as a pipe, is held as a whole and may have up to 32 MiB.
- Answers and refusals are those of the general reader, and a program with a mistake prints nothing but its refusal.

`scripts/tests/deezl.sh` gives a language's own reader every case that the general reader gets, as a file and through a pipe.

## Refusals — `[DEEZL-REFUSAL]`

A program that is not in the language, or that a rule of the language refuses, gets sentences instead of Osprey. The first line starts with `Line N`, or with `The definition is refused.` when the definition itself is at fault.

- An unexpected word is reported at its own line and column. When the word before it stands on another line, the sentence names that word and its line too.
- A program that stops too early is reported at the place right after its last word.
- A refusal by a rule names the line, and shows below it the facts that led there.

## One case — `[DEEZL-E2E]`

A case is a folder `tests/<language>/<case>` with a `program`, the data it reads and the `expected` output. `scripts/tests/deezl.sh` builds the language's definition into a compiler, gives it the program, builds the Osprey that comes back and runs it, under GC and under ARC. `expected` comes from outside Deezl: the original tool, a second program that shares no code, or a person who worked it out. A definition that uses a name of the library for something of its own fails the run.

Where a language writes files, `tests/<language>/files READER PROGRAM` prints what they hold, and that must equal `expected` too. `tests/refused-definitions/` holds definitions that must be refused, each with the sentences to say.

## Many small programs — `[DEEZL-RECORDED]`

A language can have thousands of one-line programs. `tests/<language>/batch READER` runs them all against the language's own reader and compares each with the recorded answer of the original tool. The answers are written by the tool (`tests/<language>/oracle.py`), never by Deezl. `gaps.json` lists each program that is known to differ, by reason; a program that no longer differs fails the run until it is taken off the list. `batch READER SEED COUNT` makes new programs instead, and asks the tool itself.

## Programs that nobody has seen — `[DEEZL-SEEDED]`

`tests/<language>/seeded/generate SEED COUNT FOLDER` writes programs and works out the right answers without Deezl. The repository keeps the generator and the seed, never the programs. A part of the programs is damaged on purpose. A damaged program must be refused where the answer is known to be a refusal, and must otherwise be refused or end; a crash, a hang, or Osprey that does not build is a failure. CI runs a small count with a fixed seed. Any other seed can be run by hand with `make _test_deezl SEED=77 COUNT=200`.

Numbers are compared by the language's `same`, which states how near they must be.
