# Deezl: languages that become Osprey

`src/osprey/packages/deezl` turns the definition of a language, written in Osprey, into a compiler from that language to Osprey. Its [README](../../../src/osprey/packages/deezl/README.md) shows how to write one. This page says what every definition can rely on, and how each is tested.

## The three steps — `[DEEZL-PIPELINE]`

A definition is one Osprey list. Its grammar reads a program, its rules work over what was read, and the text beside each form is the Osprey that the form becomes. All three are ordinary Osprey values: Osprey's syntax and its syntax tree know nothing of Deezl.

- Any context-free grammar is accepted, left recursion included. Reading a program costs time in step with its length, also for a sum of thousands of terms. A program that can be read two ways is refused with both readings.
- Rules run until nothing new appears. A definition whose rules could not end, or that mentions a part a form does not have, is refused before it reads a program.
- The Osprey that comes out compiles with warnings as errors.

## Refusals — `[DEEZL-REFUSAL]`

A program that is not in the language, or that a rule of the language refuses, gets sentences instead of Osprey. The first line starts with `Line N`, or with `The definition is refused.` when the definition itself is at fault.

- An unexpected word is reported at its own line and column. When the word before it stands on another line, the sentence names that word and its line too.
- A program that stops too early is reported at the place right after its last word.
- A refusal by a rule names the line, and shows below it the facts that led there.

## One case — `[DEEZL-E2E]`

A case is a folder `tests/<language>/<case>` with a `program`, the data it reads and the `expected` output. `scripts/tests/deezl.sh` builds the language's definition into a compiler, gives it the program, builds the Osprey that comes back and runs it, under GC and under ARC. `expected` comes from outside Deezl: the original tool, a second program that shares no code, or a person who worked it out. A definition that uses a name of the library for something of its own fails the run.

## Programs that nobody has seen — `[DEEZL-SEEDED]`

`tests/<language>/seeded/generate SEED COUNT FOLDER` writes programs and works out the right answers without Deezl. The repository keeps the generator and the seed, never the programs. A part of the programs is damaged on purpose. A damaged program must be refused where the answer is known to be a refusal, and must otherwise be refused or end; a crash, a hang, or Osprey that does not build is a failure. CI runs a small count with a fixed seed. Any other seed can be run by hand with `make _test_deezl SEED=77 COUNT=200`.

Numbers are compared by the language's `same`, which states how near they must be.
