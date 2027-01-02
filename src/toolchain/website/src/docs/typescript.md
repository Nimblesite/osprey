---
mlTwins: manual
layout: page
title: "TypeScript flavor: TypeScript syntax compiled to native code"
description: "Write Osprey in TypeScript syntax and compile it to a native binary, with no Node.js and no tsc. What works, what differs from TypeScript, and Express on Osprey."
permalink: /docs/typescript/
tags: [flavors, typescript, express]
---

TypeScript flavor looks like TypeScript: functions, arrow functions, interfaces, unions tagged by `kind`, template literals, object spread, `xs.map`/`filter`/`reduce`, `for … of` and ES modules. Effects use `perform<Log>().write(…)` and `handle<Log>({ … }, () => …)`.

```ts
// osprey: flavor=typescript

interface Log extends Effect {
  write(message: string): void;
}

interface Account {
  owner: string;
  balance: int;
}

function withdraw(account: Account, amount: int): Result<int, string> {
  perform<Log>().write(`${account.owner} withdraws ${amount}`);
  return amount > account.balance
    ? Error(`${account.owner} has only ${account.balance}`)
    : Success(amount);
}

function report(result: Result<int, string>) {
  switch (result.kind) {
    case "success":
      return `took ${result.value}`;
    case "error":
      return `declined: ${result.message}`;
  }
}

function main() {
  const alice: Account = { owner: "Alice", balance: 100 };
  handle<Log>({ write: (message) => console.log(`log: ${message}`) }, () => {
    console.log(report(withdraw(alice, 300)));
  });
}
```

```text
log: Alice withdraws 300
declined: Alice has only 100
```

Start the file with `// osprey: flavor=typescript`, or list it under `typescript_sources` in `osprey.toml`.

## How it differs from TypeScript

| | TypeScript flavor | TypeScript |
| --- | --- | --- |
| Run by | `osprey`, which builds a native binary | Node.js or a browser |
| Types | Inferred and checked by Osprey | Checked by `tsc`, erased at run time |
| Unannotated parameter | Inferred | `any` |
| Values | Immutable records; failure is a `Result` | Mutable objects; exceptions |
| `null`, `Promise`, Node.js API | Not available | Available |
| Imports | Osprey modules, including ported packages | npm packages |

Not built yet: classes, exceptions, `async`/`await`, and object literals with no declared type that are later used as records ([issue 405](https://github.com/Nimblesite/osprey/issues/405)). `tsc` can lint the same files, but the compiler never runs it.

## Express

The first ported package is [`@osprey/express`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/express), Express 5 in TypeScript flavor. The Express README example compiles unchanged. [Express on Osprey](/docs/tutorials/express-typescript/) serves it natively and measures it against Express on Node.js.

See the [TypeScript flavor specification](/spec/0054-typescriptflavorsyntax/).
