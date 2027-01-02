---
mlTwins: manual
layout: page
title: "Default flavor: Osprey with braces"
description: "The Default flavor of Osprey, in .osp files: functions, records, unions, match, pipes, effects and handlers in a brace syntax close to Rust and Swift."
permalink: /docs/default/
tags: [flavors, default, syntax]
---

Default is the syntax most of these docs use. It has braces, like Rust and Swift, and lives in `.osp` files, which need no marker.

```osprey
effect Log { write: fn(string) -> Unit }

type Account = { owner: string, balance: int }

fn withdraw(account, amount) = {
    perform Log.write("${account.owner} withdraws ${amount}")
    match amount > account.balance {
        true => Error { message: "${account.owner} has only ${account.balance}" }
        false => Success { value: amount }
    }
}

let console = handler Log { write message => print("log: ${message}") }

fn report(result) = match result {
    Success { value } => "took ${value}"
    Error { message } => "declined: ${message}"
}

let alice = Account { owner: "Alice", balance: 100 }
print(console(fn() => report(withdraw(alice, 300))))
```

```text
log: Alice withdraws 300
declined: Alice has only 100
```

| To write | Use |
| --- | --- |
| A function | `fn area(w, h) = w * h`, or a `{ … }` block whose last line is the result |
| A lambda | `fn(x) => x * 0.5` |
| A call with names | `scale(factor: 2.0, value: 4.0)` |
| A pipe | `3.0 \|> halve` |
| A condition | `if n > 10.0 { "big" } else { "small" }` |
| A record, a union | `type Point = { x: int, y: int }`, `type Shape = Circle { r: float } \| Dot` |

Types are inferred, so annotations are rarely needed. Start with [My first app](/docs/my-first-app/), then look things up in [keywords](/docs/keywords/), [operators](/docs/operators/) and the [syntax specification](/spec/0003-syntax/).
