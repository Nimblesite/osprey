---
layout: page.njk
title: "A Synthesizer With Proofs: How Osprey Checks Its DSP Maths"
excerpt: "Perception is a music studio written in Osprey, on the @osprey/synth library. Its DSP formulas are written in Osprey, and Lean proofs about that exact code run in CI, so a change to the maths cannot slip through unnoticed."
description: "Why mathematical proofs about audio code matter: equal-power panning, overlap-add, the FFT and antialiased waveshaping, each checked against the shipped Osprey source."
date: 2026-11-24
tags: ["blog", "audio", "synthesizer", "dsp", "daw", "formal-verification", "lean"]
author: "Christian Findlay"
readingTime: 7
image: /assets/images/blog/perception-daw-hero.png
imageWebp: /assets/images/blog/perception-daw-hero.webp
imageAlt: "Perception music studio written in Osprey showing arrangement tracks, live signal-flow synthesizer graph, and audio controls"
---

> **Correction, 27 December 2026.** This post calls Perception's audio formulas proven. Its theorems live in Perception's own repository and have not been through the checks that Osprey now asks of a proof, such as breaking the shipped code and seeing the proof fail. Read "proved" below as "Lean accepts a theorem about this formula". See [where Osprey stands today](/docs/proofs/formal-verification/#where-osprey-stands-today).

Audio code fails quietly. A wrong sign in an FFT, a pan law that is slightly off, or a window that does not quite overlap still produces sound, and it usually sounds almost right. You find the problem weeks later, as a stereo image that leans, a mix that gets louder as you pan, or a faint ripple in a spectral effect. Unit tests catch some of this, but they only check the inputs you thought to try.

[Osprey](/) is safe, elegant and fast. Perception, its music studio, takes a stronger approach to audio maths: the formulas live in ordinary Osprey code, and Lean proofs about that exact code run in CI.

{% videoPlayer "prism-daw", true %}

## Perception and @osprey/synth

[Perception](https://perceptionsynth.studio/) is a music studio written in Osprey, built on the `@osprey/synth` library. Every voice is a graph of synth components, and every module that changes the signal is visible. Its features, guides and downloads are on the [Perception website](https://perceptionsynth.studio/).

{% figure "/assets/images/blog/perception-signal-flow-patch.png", "Perception patch editor displaying a live modular synthesizer graph where every DSP node affecting the signal is visible", "In Perception, every voice is a transparent graph of @osprey/synth modules with no hidden signal processing." %}

## Why proofs matter for audio

That rule is about trust. You should be able to see what touches your signal. Proofs apply the same idea to the maths inside each module. A proof does not say a module sounds good. It says the code computes the formula it claims to compute, for every input, not only the inputs a test tried.

Here is an example. Perception pans a track with the MIDI RP-036 equal-power law. This is the shipped code from the DAW's arrangement module:

```osprey-ml
(** Equal-power pan gains for pan −1 (left) to 1 (right). *)
export panLeft pan = cos (0.7853981633974483 * (pan + 1.0))

(** Right-channel equal-power pan gain. *)
export panRight pan = sin (0.7853981633974483 * (pan + 1.0))
```

Equal power means the two channel powers always sum to one, so a sound keeps the same loudness as it moves across the stereo field. The Lean theorem `panEqualPower` states exactly that about these two functions:

```lean
theorem panEqualPower (ops : Ops α) (pan : α)
    (pythagoras : ∀ θ, ops.plus (ops.times (ops.cos θ) (ops.cos θ))
                         (ops.times (ops.sin θ) (ops.sin θ)) = ops.literal 1) :
    let θ := ops.times (ops.binary64 0x3fe921fb54442d18) (ops.plus pan (ops.literal 1))
    ArrangeMath.panLeft ops pan = ops.cos θ ∧ ArrangeMath.panRight ops pan = ops.sin θ ∧
      ops.plus (ops.times (ArrangeMath.panLeft ops pan) (ArrangeMath.panLeft ops pan))
        (ops.times (ArrangeMath.panRight ops pan) (ArrangeMath.panRight ops pan)) = ops.literal 1
```

The `ArrangeMath.panLeft` in this theorem is not a copy of the code. The proof build parses the shipped `.ospml` file with Osprey's own frontend and turns its syntax tree into the definition the theorem talks about. If someone edits the pan formula, the definition changes, and the proof fails.

{% figure "/assets/images/blog/perception-mix-stereo-pan.png", "Perception mixer view showing per-track stereo pan and level controls powered by the proved MIDI RP-036 equal-power pan law", "Perception's stereo mixer runs the exact ArrangeMath.panLeft and panRight formulas checked by panEqualPower." %}

## Proofs that fail when the code is wrong

A proof that still passes after the code breaks proves nothing. So CI also breaks the code on purpose. It applies fifty-one deliberate edits to the production source, such as flipping a sign, swapping two arguments, or changing a denominator or a cosine coefficient. For each edit it regenerates the definitions and checks that the matching theorem now fails.

Osprey's own proof kernel checks every certificate in three builds: native code with tracing GC, native code with ARC, and WebAssembly. CI also replays an old FFT certificate against an environment where a subtraction was replaced with an addition, and all three kernels must reject it.

{% figure "/assets/images/blog/dsp-pan-proof-mutants.png", "Shipped ArrangeMath.panLeft/panRight Osprey ML source, Lean panEqualPower theorem, and Perception proof-kernel replay script", "The proof pipeline translates shipped .ospml DSP functions into Lean and replays certificates across GC, ARC, and WebAssembly kernels." %}

## What is proved today

The [synthesis specification](https://github.com/Nimblesite/perception/blob/main/docs/specs/synth/dsp.md) lists each theorem, the source it checks and the paper it comes from. Among them:

- **Mixing:** sending x at gain g and y at gain h onto a bus gives g·x + h·y in either order, and the power of the mix follows Puckette's power-of-a-sum equation.
- **Overlap-add:** the spectral engine's accumulator rebuilds an unchanged signal exactly when its window products sum to one, and only then (Smith's equation 9.44, in both directions). The periodic Hann window's squared values sum to 3/2 at a hop of N/4 and to 3 at a hop of N/8, which sets the normalising gains the code uses.
- **The FFT:** the production radix-2 butterfly computes the full transform's bins from its two halves, real input gives conjugate-symmetric bins, and the transform is linear.
- **Waveshaping:** the antialiased shaper's divided difference is the average of the curve over the interval, by the fundamental theorem of calculus (Parker, Zavalishin and Le Bivic, DAFx 2016). The clippers hold their rails, and opposite inputs cancel.
- **Filters and delays:** the allpass recurrence has unit gain at steady state (Smith 5.2), and a delay line delivers every sample in arrival order.
- **Grains and envelopes:** grain windows are exactly zero at both ends, so grains start and stop without clicks.

{% figure "/assets/images/blog/perception-grain-cloud-patch.png", "Perception granular synthesizer patch displaying window and grain modules whose zero-endpoint envelope laws are formally proved", "Granular synthesis and overlap-add windows in Perception rely on proved zero-endpoint and window-sum identities." %}

## What the proofs do not claim

These proofs work over exact arithmetic, plus laws for the scalar operations that are stated in each theorem. They show that the code follows the right sequence of operations. They do not yet bound the floating-point rounding error of a whole render. A compiled FFT test separately compares every bin against the direct Fourier sum to within 1e-12, but an end-to-end numerical error bound is still open work.

The studio's own limits are listed on the [Perception website](https://perceptionsynth.studio/).

## Try it

Read the [Perception website](https://perceptionsynth.studio/), or browse the [synth source](https://github.com/Nimblesite/perception/tree/main/src/synth).
