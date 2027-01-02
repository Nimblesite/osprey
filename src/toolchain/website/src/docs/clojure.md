---
mlTwins: manual
layout: page
title: "Clojure flavor: Clojure compiled to native code, no JVM"
description: "Compile ordinary Clojure to a native binary with Osprey: no JVM, no Clojure install, no type annotations. What works, what differs from Clojure 1.12 and what is refused."
permalink: /docs/clojure/
tags: [flavors, clojure, lisp]
---

Clojure flavor compiles ordinary Clojure to a native binary. There is no JVM, you do not install Clojure, and you write no type annotations. Save this as `orders.clj` and run `osprey orders.clj --run`:

```clojure
;; osprey: flavor=clojure
(def orders
  [{:owner "Alice" :items [{:qty 2 :price 4.5} {:qty 1 :price 12.25}]}
   {:owner "Bob" :items []}])

(defn total [items]
  (reduce + (map (fn [{:keys [qty price]}] (* qty price)) items)))

(defn receipt [{:keys [owner items]}]
  (when (empty? items)
    (throw (ex-info "nothing to pay" {:owner owner})))
  (str owner " owes " (total items)))

(doseq [order orders]
  (println (try (receipt order)
                (catch Exception e
                  (str (:owner (ex-data e)) ": " (ex-message e))))))
```

```text
Alice owes 21.25
Bob: nothing to pay
```

Destructuring, multi-arity functions, `loop`/`recur`, the threading macros, `for`, `try`/`catch` and much of `clojure.core`, `clojure.string` and `clojure.set` work. Osprey's tests compare its output, byte for byte, with what Clojure 1.12.0 printed for the same programs.

## How it differs from Clojure

| | Clojure flavor | Clojure |
| --- | --- | --- |
| Run by | `osprey`, which builds a native binary | The JVM |
| A call with the wrong number of arguments | Refused before the program runs | Fails when it runs |
| Sequences | Built in full when called | Lazy |
| Numbers | 64-bit integers and doubles | Also ratios and big numbers |
| Size of a program | One file | Many namespaces |

## Strong types and pattern matching

Osprey is strongly typed, and Clojure does not change that. Every value knows its type, and text is never turned into a number to make a sum work. `(+ 1 "2")` stops the program:

```text
Execution error (ClassCastException): A string is not a number: "2"
```

A Clojure value has Osprey's type [`any`](/docs/types/any/), so this mistake is found when the line runs, not when the program compiles. The other flavors find it when they compile.

Underneath, Osprey uses [pattern matching](/docs/keywords/match/) on the type and structure of values: `+` is an Osprey `match` on what its two arguments are. Clojure has no `match` of its own, so a `.clj` file uses destructuring, `cond` and questions such as `map?` and `string?`. To write `match` yourself, use another flavor.

## Not supported yet

- `atom`, `ref`, `agent` and `binding`
- `lazy-seq`, `iterate`, endless `(range)` and transducers
- `defmacro`, records, protocols and multimethods
- Regular expressions, `format`, `print` and `pr`
- Java classes, apart from the common exceptions
- Osprey projects, effects and packages, and `--memory=ownership`

The compiler names what it refuses:

```text
1:13: Osprey's Clojure flavor does not support `atom`. Rewrite this code without it.
```

See the [Clojure flavor specification](/spec/0061-clojureflavorsyntax/) and the [example programs](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/clojure), including a calculator and the Game of Life.
