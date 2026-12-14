# Resumption multiplicity tests

Control operations declare how often their continuation may be resumed: `control abort` or `control once`, which bare `control` means. Multishot (`many`, `replayable`) is deferred and rejected ([MULTI-DEFERRED]). Retrying a payment request inside an arm is different from resuming twice and repeating the email in the remaining computation.

The [effects specification](../../../../../docs/specs/language/0017-AlgebraicEffects.md) defines multiplicity and replay. [The effects plan](../../../../../docs/plans/safety/algebraic-effects-and-structured-concurrency.md) tracks delivery. This directory holds accepted cases; rejection fixtures live in [`src/osprey/examples/failscompilation`](../../../examples/failscompilation).

## What the paired suite pins

`multiplicity.test.{osp,ospml}` are twins sharing one golden. Two cases are
`[MULTI-FALSIFY]` case 1 and its mirror image:

- a `once` arm that **retries internally** — consulting the gateway a second
  time inside the arm — still answers its request exactly once, so the body's
  `Email.deliver` runs once whether or not the charge was retried;
- a `once` arm that **declines to resume** drops the continuation, so the
  receipt in the un-run remainder is never sent at all. `once` is affine, not
  linear: resuming zero times is always permitted.

The retry arm also holds two `resume` sites on different `match` branches. That
is the positive control for `[MULTI-HANDLE-ONCE]`, which is a rule about one
control **path**: reading it as "does this arm contain a `resume`" would reject
this program, and the shape is the sanctioned exception-style handler.

The effect is `Email.deliver`, not `Email.send`, only because `send`
is a hard keyword in the ML flavor and the twins must be the same program.

Two further cases cover the rest of the surface:

- **the shared helper.** One unannotated `applyTwice(f, x)` serves a callback over `Random.next`, a bare `control` operation, and a callback over the value operation `Email.deliver`. This proves the helper works with both operation contracts.
- **the contextual keywords.** `abort`, `once`, `many` and `replayable` are
  declared as operation NAMES (legal even though the `many` and `replayable`
  modifiers are rejected), performed, handled, and bound as ordinary values
  in the same file. Nothing in this axis is reserved outside the marker slot of
  an operation declaration.

## Run them

```sh
target/release/osprey src/osprey/tests/effects/multiplicity/multiplicity.test.osp --run --quiet
zsh src/toolchain/crates/run_test_corpus.sh gc
OSPREY_ARC_DEBUG=1 zsh src/toolchain/crates/run_test_corpus.sh arc
```

Both need `resume`, which `wasm32` has no representation for, so both are listed
in [`src/osprey/tests/WASM_UNPORTABLE.txt`](../../WASM_UNPORTABLE.txt) — naming
`Charge.charge`, the operation whose request cannot be suspended, rather than the
`resume` keyword ([MULTI-WASM]).
