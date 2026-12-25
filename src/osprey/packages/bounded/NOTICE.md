# @osprey/bounded: licensing and attribution

The Osprey implementation is provided under the normal [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia. This is an original clean-room Osprey implementation; no third-party upstream source code is incorporated.

Its cross-module guarantee propagation and builtin/narrowing workflow draw on the design of Perception's guarantees gate ([Nimblesite/perception](https://github.com/Nimblesite/perception), `src/proofs/guarantees`, MIT), also by NIMBLESITE PTY LTD, Australia. All interval arithmetic, builtin, and narrowing soundness theorems are formalized in Lean (`src/toolchain/benchmarks/proof/tools/BoundedIntervals.lean` and `BoundedNarrowing.lean`) and replayed in Osprey's proof kernel.
