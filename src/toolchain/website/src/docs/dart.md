---
mlTwins: manual
layout: page
title: "Dart flavor: Dart 3 and Flutter code compiled by Osprey"
description: "Write Dart 3 and compile it with Osprey: no Dart VM, no pub. See how classes, setters, null, throw, State and async become Osprey records, effects and handlers, and how to call Dart from another flavor with dartRun."
permalink: /docs/dart/
tags: [flavors, dart, flutter]
---

Dart flavor is Dart 3 syntax compiled by Osprey. There is no Dart VM, no `pub` and no garbage-collected Dart heap: a `.dart` file becomes the same syntax tree every other flavor becomes, then the same native binary. It exists so Flutter code can run on Osprey; the port of the framework is [Flosprey](https://flosprey.dev/), and [the Wonderous film](/docs/examples/#flosprey-flutter-apps-without-flutters-engine) shows a whole app running on it.

```dart
// osprey: flavor=dart
class Counter {
  int _count = 0;
  int get count => _count;
  set count(int value) {
    _count = value;
  }
}

void main() {
  final counter = Counter();
  counter.count = counter.count + 2;
  print(counter.count); // 2
}
```

## How Dart becomes Osprey

Osprey has no objects, no mutation and no exceptions. Each Dart feature is rewritten into something Osprey does have:

| You write in Dart | Osprey compiles it as |
| --- | --- |
| A class with only `final` fields | A record. Each method is a plain function whose first parameter is `this` |
| A class whose fields change (a setter, `_count++`, `list[i] = v`) | A numbered slot in a store. The object is the slot's number; an effect handler holds the fields |
| A static field or top-level variable that changes | One cell held by an effect handler |
| `xs.add(e)`, `m.remove(k)`, `m[k] = v` on a local, field or top-level `List` or `Map` | A new list or map bound to the same name, carried out of loops and branches |
| `sealed class` and its subclasses | One union type; `switch` must cover every case |
| `abstract class` with subclasses | One record holding the fields and a closure per method, so a call picks the subclass's method |
| A class of only `static` members | A module |
| `enum` | A union of plain cases |
| A getter, setter or named constructor | The functions `Class_name`, `Class_set_name` and `Class_ctorName` |
| `T?` and `null` | `Option<T>`: `Some` or `None` |
| `throw` and `try`/`catch` | The `DartThrow` effect and a handler for it |
| `State<W>` and `setState` | An effect that holds the state's fields between builds |
| `async`, `await`, `Future<T>` | Dropped: the call has finished when it returns |
| `int` `+ - *` | Wrapping arithmetic, as in Dart |

## Call Dart from another flavor

A Dart library is an Osprey module: `import flutter::Widgets`, then `Widgets::build (…)`. Two effects reach the caller:

- **`DartThrow`.** Dart code that can throw needs `handle dart_core::Errors::DartThrow` around it.
- **Stores.** Dart objects that change live in stores. A `main` runs under every store automatically. Any other function the host calls, such as a C export, wraps its work in `dartRun`:

```osprey-ml
frame (tab : int) = dartRun (\() => Widgets::pickTab tab)
```

## What Dart flavor does not do yet

The supported surface is listed, rule by rule, in the [Dart flavor specification](/spec/0057-dartflavorsyntax/). Open gaps are tracked as [Dart flavor issues](https://github.com/Nimblesite/osprey/issues?q=is%3Aissue+is%3Aopen+%22Dart+flavor%22).

## Use Dart in a project

List every Dart file in `osprey.toml`, imports before the files that import them:

```toml
[project]
name = "shop"
source_roots = ["."]
default_namespace = "shop"
entry = "lib/main.dart"
dart_sources = ["lib/cart.dart", "lib/main.dart"]
```

A single file needs no project: start it with `// osprey: flavor=dart` and run `osprey main.dart --run`. `package:` imports resolve through `.dart_tool/package_config.json`.

## Specification

- [Dart flavor syntax](/spec/0057-dartflavorsyntax/): every supported construct, rule by rule.
- [Language flavors](/spec/0023-languageflavors/): how every flavor lowers into the shared syntax tree.
- [Osprey for AI agents](/docs/for-ai/#dart-flavor): the same contract as directives.
