---
mlTwins: manual
layout: page
title: "ML flavor: Osprey with indentation"
description: "The ML flavor of Osprey, in .ospml files: indentation for blocks, spaces for function calls and partial application, in the style of OCaml, Haskell and F#."
permalink: /docs/ml/
tags: [flavors, ml, syntax, ocaml, haskell, fsharp]
---

ML flavor is for people who like OCaml, Haskell or F#. Indentation makes the blocks, a space calls a function, and there is no `fn` or `let`. Files end in `.ospml`.

```osprey-ml
effect Log
    write : string => Unit

type Account =
    owner : string
    balance : int

withdraw account amount =
    perform Log.write "${account.owner} withdraws ${amount}"
    match amount > account.balance
        true => Error(message = "${account.owner} has only ${account.balance}")
        false => Success(value = amount)

console = handler Log
    write message => print "log: ${message}"

report result = match result
    Success value => "took ${value}"
    Error message => "declined: ${message}"

alice = Account(owner = "Alice", balance = 100)

print (console (\() => report (withdraw alice 300)))
```

```text
log: Alice withdraws 300
declined: Alice has only 100
```

Parameters separated by spaces are curried, so a call with fewer arguments gives back a function:

```osprey-ml
scale factor value = factor * value
double = scale 2.0
halve = \x => x * 0.5
size n = if n > 10.0 => "big" else "small"

print "${double 4.0} ${halve 3.0} ${size (double 8.0)}"
```

```text
8.0 1.5 big
```

| To write | ML | Default |
| --- | --- | --- |
| A curried function | `scale factor value = …` | `fn scale(factor) = fn(value) => …` |
| A function called with all its arguments | `scale (factor, value) = …` | `fn scale(factor, value) = …` |
| A lambda | `\x => x * 0.5` | `fn(x) => x * 0.5` |
| A function of nothing | `main () = …` | `fn main() = …` |
| A record | `Account(owner = "Alice", balance = 100)` | `Account { owner: "Alice", balance: 100 }` |

A `match` whose arms sit on their own lines cannot go inside brackets: move it into a named function.

See the [ML flavor specification](/spec/0024-mlflavorsyntax/).
