# Clojure Flavor Syntax

The Clojure flavor compiles ordinary Clojure, as Clojure programmers write it, to a native program. There is no JVM and no Clojure at run time. A program needs no type annotation: every value is Osprey's [`any`](0004-TypeSystem.md#the-any-type--type-any), and the compiler writes the matches that find out what a value is.

```clojure
;; osprey: flavor=clojure
(defn total [items]
  (reduce + (map (fn [{:keys [qty price]}] (* qty price)) items)))

(println (total [{:qty 2 :price 4.5} {:qty 1 :price 12.25}]))  ; 21.25
```

It is built the way the [Python flavor](0041-PythonFlavorSyntax.md) is: its own folder, its own concrete syntax tree, and a lowering to the AST that every flavor shares. Nothing was added to the AST for it.

## Boundary — [FLAVOR-CLOJURE-BOUNDARY]

- What the flavor accepts does what Clojure 1.12 does with it. The expected output of each test and example was written by Clojure 1.12.0, never by Osprey.
- What it does not accept is refused with a message that names it, at compile time wherever that is possible.
- A Clojure program that needs `any` cannot build in a project that [turns `any` off](0004-TypeSystem.md#turning-any-off--type-any-off). It gets one error, at its first form, however much it holds.

## Selecting it — [FLAVOR-CLOJURE-SELECT]

A `.clj` file is Clojure. So is a source whose first lines hold `;; osprey: flavor=clojure`, and one compiled with `--flavor=clojure`.

## Syntax tree — [FLAVOR-CLOJURE-CST]

`tree-sitter-clojure-orchard` gives the concrete syntax tree. The reader turns it into Clojure's own forms: lists, vectors, maps, sets, symbols, keywords and literals, each with its place. Macros and special forms work on those. An unbalanced bracket is reported where it stands.

## Literals — [FLAVOR-CLOJURE-LITERALS]

| Written | Value |
|---|---|
| `42`, `-7`, `0x2A`, `052` | a 64-bit whole number |
| `1.5`, `1e10`, `##Inf`, `##-Inf`, `##NaN` | a double |
| `"text\n"` | text |
| `\a`, `\space`, `\newline`, `\u0041` | a character |
| `:key`, `:space/key` | a keyword |
| `true`, `false`, `nil` | themselves |
| `[1 "a" :b]`, `{:a 1}`, `#{1 2}` | a vector, a map, a set, of any mixture |
| `'(1 a)`, `'name` | the form itself, as data |
| `#(+ % %2)` | a function of `%1` and `%2` |

A number outside 64 bits, a ratio, an `N` or `M` number, a key without a value and a key written twice are refused. A literal map or set whose keys only turn out equal when it is built, as `#{a b}` may, throws `IllegalArgumentException` with `Duplicate key`, as in Clojure. `hash-map`, `set` and the like take equal keys.

## Values — [FLAVOR-CLOJURE-VALUES]

An `any` in a Clojure program holds one of: a whole number, a double, text, a boolean, `nil`, a keyword, a symbol, a character, a vector, a list, a map, a set, a function, an exception. `int?`, `double?`, `string?`, `boolean?`, `nil?`, `keyword?`, `symbol?`, `char?`, `vector?`, `list?`, `seq?`, `map?`, `set?` and `fn?` tell them apart. Each is an arm over `any` ([TYPE-ANY-REIFIED](0004-TypeSystem.md#matching-on-type--type-any-reified)). The flavor adds no run-time type information.

- Only `nil` and `false` are false.
- Upper and lower case change the letters `a` to `z` only, as Osprey's own do: `(str/upper-case "é")` is `"é"`, where Clojure says `"É"`.
- **[FLAVOR-CLOJURE-TEXT]** `count`, `subs`, `nth`, `get` and `compare` count text in UTF-16 units, as Java does: `(count "😀")` is 2. Osprey's text holds whole characters, so `subs`, `nth` and `get` throw `UnsupportedOperationException` where Java would answer half of one. Text taken as a sequence gives an emoji in one piece, where Clojure gives two halves: `(count (seq "😀"))` is 1, not 2.
- `(= 1 1.0)` is `false` and `(== 1 1.0)` is `true`. A vector equals a list with equal items. Maps and sets are equal whatever their order.
- A whole number that leaves 64 bits throws `ArithmeticException` with `long overflow`. It never wraps.
- `println` and `str` write a double as Java does: `1.0`, `1.0E10`, `1.0E-5`.
- A map or set keeps the order its entries were added in. Clojure promises no order, and keeps this one for maps of up to eight entries.

## Runtime — [FLAVOR-CLOJURE-RUNTIME]

The runtime is written in Osprey and bundled into the program under names of the space `clojure_core`. A program is flat: its definitions and the runtime's stand side by side at the top level, each under a name no other can take. No lint reports on the runtime ([TYPE-WARNINGS-BUNDLED](0004-TypeSystem.md#bundled-library-code-is-not-the-users-type-warnings-bundled)).

## Names — [FLAVOR-CLOJURE-NAMES]

A name is a local, then a definition of the file, then a function of Clojure's libraries. As in Clojure, a name is defined above the code that uses it, or `declare`d there. A name nobody defined is an error at its place. `(ns …)` and `(require …)` take `clojure.string` and `clojure.set` with `:as` and `:refer`. `(:refer-clojure :exclude [name])` leaves a name to the program, and `clojure.core/name` still reaches Clojure's.

## Top level — [FLAVOR-CLOJURE-TOP-LEVEL]

The forms of a file run once, in the order they are written. `(def name value)` keeps a value. The first form that throws ends the program: it prints `Execution error (Class): message` and exits with status 1, and nothing after it runs. A program without an error exits with 0.

A name is defined once. A `declare`d function has to be defined before any form that runs.

## Special forms — [FLAVOR-CLOJURE-SPECIAL-FORMS]

`def`, `defn`, `defn-`, `declare`, `do`, `fn`, `if`, `let`, `loop`, `quote`, `recur`, `throw`, `try`.

## Functions — [FLAVOR-CLOJURE-FUNCTIONS]

A function has one body for each number of arguments, and one more with `& rest`. A call that names a function and passes a number of arguments it does not take is refused at compile time. A call through a value throws `ArityException`. A keyword, a map, a set and a vector can be called, as in Clojure.

## Loops — [FLAVOR-CLOJURE-RECUR]

`recur` calls its `loop` or function again and uses no stack. It has to be the last thing its body does. Anywhere else it is refused, as in Clojure.

## Destructuring — [FLAVOR-CLOJURE-DESTRUCTURING]

`[a b & more :as all]` and `{:keys [a b] :strs [c] :or {a 1} :as all, d :d}`, one inside the other to any depth, in `let`, `loop`, `fn`, `defn`, `for` and `doseq`.

## Macros — [FLAVOR-CLOJURE-MACROS]

`->`, `->>`, `and`, `as->`, `assert`, `case`, `comment`, `cond`, `cond->`, `cond->>`, `condp`, `doseq`, `dotimes`, `doto`, `for`, `if-let`, `if-not`, `if-some`, `or`, `some->`, `some->>`, `when`, `when-first`, `when-let`, `when-not`, `when-some`. `for` and `doseq` take `:when` and `:let`. A macro calls Clojure's own functions, whatever the program calls its own.

## Library — [FLAVOR-CLOJURE-LIBRARY]

`osprey-syntax/src/clojure/core.clj` holds the functions of `clojure.core`, `clojure.string` and `clojure.set` that programs may call. A program is bundled with the ones it uses.

Sequences are whole lists, never lazy. `map` and `filter` do their work when they are called, so `(map println [1 2])` prints even when nothing reads its result, where Clojure prints only once something does.

## Errors — [FLAVOR-CLOJURE-ERRORS]

`(throw (ex-info message data))`, `(throw (Exception. message))` and `try` with `catch` and `finally` work as in Clojure. `catch` takes `Throwable`, `Exception`, `RuntimeException`, `ExceptionInfo`, `ArithmeticException`, `ClassCastException`, `IllegalArgumentException`, `IllegalStateException`, `IndexOutOfBoundsException`, `NullPointerException`, `NumberFormatException` and `UnsupportedOperationException`. `ex-message`, `ex-data`, `ex-cause` and `.getMessage` read one.

An error the runtime throws has Clojure's class. Its message is Clojure's for `Divide by zero` and `long overflow`. For a value of the wrong kind it is Osprey's own, and says what the value is: `A string is not a number: "x"`. `nil` in the place of a number, a function or a named value throws `NullPointerException`.

## Not supported — [FLAVOR-CLOJURE-REFUSED]

Each of these is refused by name. The [plan](../../plans/flavors/clojure-flavor.md) says which come next.

- Endless and lazy sequences: `iterate`, `cycle`, `lazy-seq`, `(range)`, `(repeat x)`, and transducers.
- Mutable references: `atom`, `ref`, `agent`, `volatile!`, `binding`.
- Macros of your own, records, protocols, multimethods.
- Regular expressions, `format`, ratios, big numbers, sorted maps and sets.
- `print` and `pr`, because Osprey's `print` always ends the line.
- Java classes and methods, other than the exceptions above.
- Programs of more than one Clojure file.
- `--memory=ownership`: it wants one owner for each value, and Clojure code shares its values freely. The compiler names the first value that needs a second owner.

## Verification — [FLAVOR-CLOJURE-VERIFICATION]

Tests alone hold this flavor. `osprey-cli/tests/clojure_flavor.rs` runs under garbage collection and reference counting, and compares every byte with what Clojure 1.12.0 printed:

- the programs in [`src/osprey/examples/clojure`](../../../src/osprey/examples/clojure/README.md);
- `clojure_flavor/conformance.clj`, about 190 expressions under the IDs of this page.

`clojure_flavor/refusals.rs` holds the message of each refusal and each error.
