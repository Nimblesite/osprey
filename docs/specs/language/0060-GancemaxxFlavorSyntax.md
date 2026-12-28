# Gancemaxx Flavor Syntax

**`[FLAVOR-GANCE]`** Gancemaxx is a flavor in which code says only what the reader needs: no `main`, no `match`, no effect names, no brackets that carry nothing, and one mark for each idea that comes up on every page. It adds no meaning of its own. Every form below is another spelling of something Osprey already has. ([Plan](../../plans/flavors/gancemaxx-flavor.md))

```text
Line    = sku, qty
Payment = Approved id | Declined why

⚡now = clockText
⚡log = 📢 "{⚡now} {_}"

cost  = .qty * ⚡price .sku
short = ⚡stock .sku < .qty
ship  = ⚡take .sku .qty

checkout cart
    []        → "empty cart"
    any short → "sold out"
    _         →
        ✅ total <- try Σ cart ▸ cost else "too much to add up"
        ⚡charge total
            Approved id  →
                cart ▸ ship
                ⚡log "paid {total}"
                "order {id}: {total}"
            Declined why →
                ⚡log "declined: {why}"
                "no sale: {why}"

shelf = 🎭
    price "tea" → 4
    price _     → 9
    stock _     → 10
    take sku n  → ⚡log "took {n} {sku}"

rich  = 🎭 charge _ → Approved "T-1"
broke = 🎭 charge _ → Declined "card refused"

cart = [Line "tea" 2, Line "cake" 1]

🎭 now = "12:00"
📢 checkout cart 🎭 shelf, rich
📢 checkout cart 🎭 shelf, broke
```

It prints:

```text
12:00 took 2 tea
12:00 took 1 cake
12:00 paid 17
order T-1: 17
12:00 declined: card refused
no sale: card refused
```

## Boundary

`[FLAVOR-GANCE-BOUNDARY]` The frontend lowers to the canonical AST and adds no node to it ([FLAVOR-BOUNDARY](0023-LanguageFlavors.md#canonical-ast-boundary)). No rule here depends on an inferred type: names, input counts and layout decide every reading. What this document does not mention is spelled and behaves as in [ML](0024-MLFlavorSyntax.md): layout, comments, signatures, lambdas, lists, maps, indexing, `mut` cells, fibers, externs and contracts.

`[FLAVOR-GANCE-SELECT]` The extension is `.ospg`, the CLI spelling is `--flavor gancemaxx`, and the marker is `// osprey: flavor=gancemaxx`. Precedence follows [FLAVOR-SELECT](0023-LanguageFlavors.md#flavor-selection).

`[FLAVOR-GANCE-ONE-READING]` No program has two readings. Where two rules could both apply, the form is refused and the message says where to put the brackets.

## Marks

`[FLAVOR-GANCE-MARKS]` Each mark has a spelling that any keyboard can type. Both compile to the same program, and `osprey fmt` writes the mark.

| Mark | Typed | Meaning |
| --- | --- | --- |
| `→` | `=>` | This case gives that |
| `▸` | `~>` | Do this to each one |
| `?` | `?` | Keep the ones that; with a `:`, choose one of two |
| `≠` | `!=` | Is not equal |
| `Σ` | `sum` | Add them up |
| `✅` | `ok` | A good result |
| `❌` | `no` | A failure |
| `🛟` | `or` | If it failed, carry on with this |
| `⚡` | `ask` | Ask whoever is handling this |
| `🎭` | `with` | Decide who answers |
| `📢` | `print` | Print |

`[FLAVOR-GANCE-MARKS-EXACT]` A mark is one Unicode character. A look-alike (`✔`, `☑`, `✖`, `❎`, `▶`, `►`, `∑`) and a mark followed by a variation selector are refused, and the message names the mark that was meant.

`[FLAVOR-GANCE-EMOJI-NAME]` An emoji of one character that is not a mark may name a function: `🔔 = notify`. `name = f` makes `name` another name for `f`, whether `f` is a definition, an import, a builtin or an extern.

`[FLAVOR-GANCE-VERB]` `📢`, `Σ` and a function named by an emoji take everything to their right as their last input when they stand at the start of a line or after `=`, `<-`, `→`, `try` or `(`. After `▸` or `?`, or as an input, they are ordinary functions: `rows ▸ 📢`. `⚡` belongs to the name it touches and takes inputs as any function does.

## Names and equality

`[FLAVOR-GANCE-EQUALS]` The first `=` of a definition names something. Every other `=` in an expression compares, as `==` does in ML. A line in a block that compares two names is written in brackets: `(a = b)`.

`[FLAVOR-GANCE-TEXT]` `{e}` inside a string inserts `e`, as `${e}` does in ML. `\{` is a plain brace.

`[FLAVOR-GANCE-CLAMP]` `+|`, `-|` and `*|` are `satAdd`, `satSub` and `satMul`, with the precedence of `+`, `-` and `*`.

## The program

`[FLAVOR-GANCE-PROGRAM]` The lines at the left margin are the program. There is no `main`, and defining one is an error that says so.

- `[FLAVOR-GANCE-PROGRAM-DEFINE]` `name = e` at the left margin defines. Definitions are visible in the whole file, in any order. One without inputs is worked out each time it is used, under the handlers in force there, so `greet = "Hello, {⚡name}"` follows whoever answers `name`.
- `[FLAVOR-GANCE-PROGRAM-RUN]` Every other line runs once, top to bottom. `x <- e` runs `e` and keeps the answer for the lines below it. A definition that uses `x` is an error that suggests an input.
- `[FLAVOR-GANCE-PROGRAM-HANDLE]` `🎭` on a line of its own at the left margin covers the lines that run after it.
- `[FLAVOR-GANCE-PROGRAM-ENTRY]` Only the entry file and test files may hold lines that run. In any other file such a line is an error. Tests are ordinary lines, and `args ()` gives the command line.
- `[FLAVOR-GANCE-PROGRAM-STATUS]` A program that reaches its end exits with status 0.

`[FLAVOR-GANCE-BLOCK]` Inside a body, `x = e` and `x <- e` both work out `e` once, there. The last line of a body is its answer.

## Functions and currying

`[FLAVOR-GANCE-FN]` `add x y = x + y` declares one function with two inputs. A declaration never chooses between curried and flat; each call does.

| Written | Means |
| --- | --- |
| `add 1 2`, `add (1, 2)` | The same single call. Neither makes a closure |
| `add 1` | A function that waits for `y` |
| `add _ 2` | A function that waits for `x` |
| `add` as a value | Takes its inputs together |
| `add _` as a value | Takes its inputs one at a time |

- `[FLAVOR-GANCE-CURRY-COUNT]` The number of inputs of a named function comes from where it is declared: a definition, import, builtin, extern or constructor, in any flavor. An ML curried function and a flat one are therefore called the same ways. `g = f` keeps the count of `f`.
- `[FLAVOR-GANCE-CURRY-VALUE]` A function received as a value has no declaration to count. `f 1 2` gives it inputs one at a time and `f (1, 2)` gives them together, as in ML. Where that differs from the function that was passed, the error suggests `add` or `add _`. `(g _ _)` turns a one-at-a-time value into one that takes its inputs together.
- `[FLAVOR-GANCE-CURRY-LIST]` A bracketed list alone after a function, with as many items as the function has inputs, is its inputs.
- `[FLAVOR-GANCE-CURRY-WAIT]` The inputs of a waiting function are worked out once, when they are given. Its body, and every effect in it, runs when the last input arrives.

## The thing being worked on

`[FLAVOR-GANCE-ITEM]` `_` and a leading dot stand for an input that has no name.

- `[FLAVOR-GANCE-ITEM-DOT]` `.qty` is the field `qty` of the item, or the function `qty` applied to it. A dot reads through brackets: `cost = .qty * ⚡price .sku` has one input.
- `[FLAVOR-GANCE-ITEM-HOLE]` `_` makes a function of the nearest brackets, stage or right side it stands in. Each `_` in a call is another input, left to right; anywhere else every `_` is the same one. In a string it reads as it would outside: `⚡log = 📢 "{⚡now} {_}"`.
- `[FLAVOR-GANCE-ITEM-SPACE]` A dot that touches the word before it reads a field of that word. A dot after a space starts a new input: `kind.opened` is a field, `kind .opened` a call.
- `[FLAVOR-GANCE-ITEM-NEAREST]` `▸`, `?`, `any` and `all` each set the item for what follows them.

`[FLAVOR-GANCE-ON]` `on store` at the left margin makes `store` the first input of every function below it in the file. There, a leading dot reads `store`, a lone `.` is `store`, and `.(saved = text)` is `store` with that field changed. A call `.save path` passes `store` along. `.name` is the function of that name below `on` when there is one and a field of `store` otherwise, so a type declared in the file may not have a field with such a function's name.

## Lists

`[FLAVOR-GANCE-EACH]` `xs ▸ f` is `mapList (xs, f)`. On a line whose answer nobody uses it is `forEachList (xs, f)`.

`[FLAVOR-GANCE-KEEP]` `xs ? test` is `filterList (xs, test)`. A test may start with an operator: `rows ? ≠ ""`.

`[FLAVOR-GANCE-STAGE]` In a stage the item is the first input, as after `|>`: `rows ? has "ERROR"` tests `has row "ERROR"`, and `xs ▸ sub 1` takes 1 from each. In brackets the stage is an ordinary function value: `xs ▸ (sub 1)` takes each from 1.

`[FLAVOR-GANCE-EITHER]` `|` between last inputs asks each in turn and stops at the first that holds: `has "ERROR" | "error"`.

`[FLAVOR-GANCE-CHOOSE]` `test ? a : b` is `if test => a else b`. An expression that holds both a filter and a choice needs brackets around one of them.

`[FLAVOR-GANCE-SUM]` `Σ xs` adds a list of `int` from 0 with checked `+`. `any test` and `all test` are functions of a list and stop at the first item that decides the answer.

## Match in place

`[FLAVOR-GANCE-MATCH]` Indented `case → answer` lines match on the value directly above them. There is no `match` word.

```text
⚡charge total
    Approved id  → "order {id}"
    Declined why → "no sale: {why}"
```

A yes/no function is a case by itself:

```text
hot = .degrees > ⚡limit

warn
    hot → ⚡alert "{.room} is too hot: {.degrees}"
    _   → "ok"
```

- `[FLAVOR-GANCE-MATCH-SUBJECT]` Under an expression the cases match its value. Under a function's name and inputs they match its last input; with no named input, they match the one it is given. A name whose cases follow it with no input is a function of one input. Under `name =` they match nothing and are refused.
- `[FLAVOR-GANCE-MATCH-BARE]` Cases that are the last lines of a block, level with the lines before them, match on nothing. Each is a condition or `_`.
- `[FLAVOR-GANCE-MATCH-CASE]` A case is a condition when it starts with a dot, `any`, `all`, a prefix `!` or a name already in scope, or when it holds an operator. It is a pattern when it is a constructor, a literal, `✅`, `❌`, a list, `_` or a new name.
- `[FLAVOR-GANCE-MATCH-CONDITION]` In a condition, `any`, `all` and a leading dot read the value being matched, except that below `on` a leading dot reads `store`.
- `[FLAVOR-GANCE-MATCH-TEST]` A condition that is a call waiting for one more input is given the value being matched, as its first input, as in a [stage](#lists): `hot →` asks `hot value` and `has "ERROR" →` asks `has value "ERROR"`. Under `!`, `&&` and `||` each side is read alike. The [declared input count](#functions-and-currying) decides, so a name that waits for nothing is asked as it stands. Refused, with what to write instead: a call that waits for more than one input, one that waits where cases match on nothing, a function received as a value (give it its input: `test x →`), and a function below `on` without its dot (`.unsaved →`).
- `[FLAVOR-GANCE-MATCH-ANSWER]` In an answer, a leading dot reads the input of a function that has not named it, or `store` below `on`. Elsewhere it is refused and the message asks for a name in the pattern.
- `[FLAVOR-GANCE-MATCH-ORDER]` Cases are tried from the top. `_` is every other value. Exhaustiveness follows [Pattern Matching](0007-PatternMatching.md), and a condition never counts towards it.
- `[FLAVOR-GANCE-MATCH-BLOCK]` An answer may be an indented block, and its last expression may have cases of its own.
- `[FLAVOR-GANCE-MATCH-BRACKETS]` Inside brackets there is no layout, so cases on lines of their own there are refused.

## Failure

`[FLAVOR-GANCE-RESULT]` `✅ x` is `Success(value = x)` and `❌ e` is `Error(message = e)`, in expressions and in patterns.

`[FLAVOR-GANCE-STOP]` `✅ x <- step else why → answer` keeps the good value as `x`. On a failure the function's answer is `answer`, and the lines below do not run. `why →` may be left out. Any pattern may stand where `✅ x` does: `Valid n <- lookup id else []`.

`[FLAVOR-GANCE-FALLBACK]` `e 🛟 d` is `e ?: d`: the value of `e`, or `d` when `e` failed. An arithmetic fault becomes a result with `try`, as everywhere in Osprey: `📢 try report 🛟 "arithmetic fault"`.

## Effects

`[FLAVOR-GANCE-ASK]` Every operation is an effect of its own, named after the operation. `⚡price sku` performs `price`.

| Written | Means |
| --- | --- |
| `⚡now = clockText` | An effect function with a default answer ([EFFECTS-FN](0017-AlgebraicEffects.md#effect-functions-effects-fn)) |
| `⚡name : string` | An effect function without one ([EFFECTS-FN-ABSTRACT](0017-AlgebraicEffects.md#effect-functions-effects-fn)) |
| `⚡price sku`, declared nowhere | An implied effect with that one operation ([EFFECTS-IMPLICIT](0017-AlgebraicEffects.md#implicit-effects-effects-implicit)) |
| `⚡Shop.price sku` | The operation `price` of the declared effect `Shop` |

- `[FLAVOR-GANCE-ASK-WHOLE]` An operation is asked when it has all its inputs. A waiting `⚡log` asks nothing until the last one arrives.
- `[FLAVOR-GANCE-ASK-COUNT]` An operation declared nowhere takes the inputs its calls give it, and every call and answer must agree on how many.
- `[FLAVOR-GANCE-ASK-CLASH]` Two operations of one name in scope are an error that lists both. The long name picks one.

`[FLAVOR-GANCE-ANSWER]` `🎭` answers operations. `🎭 now = "12:00"` answers one. An indented `operation inputs → answer` list answers several, and lines for one operation are tried from the top.

- `[FLAVOR-GANCE-ANSWER-SCOPE]` After an expression, `🎭` covers that expression. On a line of its own it covers the rest of the block. As a value (`shelf = 🎭 …`) it covers nothing until it is used.
- `[FLAVOR-GANCE-ANSWER-NEST]` `e 🎭 a, b` installs `a`, then `b` inside it. Consecutive `🎭` lines nest the same way. An answer runs outside its own handler, so `b` may ask what `a` answers.
- `[FLAVOR-GANCE-ANSWER-GROUP]` The answers of one list are installed together. An answer that asks for an operation of its own list is refused, because which came first would decide the result.
- `[FLAVOR-GANCE-ANSWER-BRACKETS]` A `🎭` inside a comma list stands in its own brackets.

## Types

`[FLAVOR-GANCE-TYPE]` A capital on the left of `=` declares a type. `Line = sku, qty` is a record and `Payment = Approved id | Declined why` a union.

- `[FLAVOR-GANCE-TYPE-FIELD]` Each entry is a field name, with its type after it when it is written: `Line = sku string, qty int`. A field without a written type gets a type parameter of its own. An exported type writes every field's type.
- `[FLAVOR-GANCE-TYPE-ONE]` A record of one field writes its type or a trailing comma: `Name = first,`. A capital name for an existing type is an alias: `Id = int`.
- `[FLAVOR-GANCE-TYPE-BUILD]` A constructor takes its fields in order, by name, or both: `Line "tea" 2`, `Line(sku = "tea", qty = 2)`. A name alone in the bracketed form fills the field of that name: `Session(db, inbox)`.

## Files and names

`[FLAVOR-GANCE-MODULE]` A file is a module. `shop/cart.ospg` under a source root is the module `shop::Cart`. No `namespace` or `module` line is written.

`[FLAVOR-GANCE-PUBLIC]` `*` after a defined name exports it: `openSession* daemon db = …`. Uses do not repeat the star.

`[FLAVOR-GANCE-OPEN]` `open Ledger, ui.Lists` brings the exported names of those modules into scope. A name that two of them export is an error where it is used, and `Ledger.owner` picks one.
