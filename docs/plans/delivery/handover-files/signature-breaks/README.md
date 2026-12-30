# Three signatures that still have to be put right

The four patches here are drafts by session_01Rmp6ZK4jnCoqEhf9fHiKDX. None has been checked: not compiled, not run through `check-signatures.sh`, not committed.

- `negationFits_iff`: in that session's line, replace the break `rmp6zk-fold-negation-only-of-32-bits` (it does what `rmp6zj-fold-neg-large-refused` does) with `rmp6zk-fold-negation-not-of-a-negative`, for example with input `-46`. The other break, `rmp6zk-fold-negation-odd-only` with input `46`, was not found to be a twin.
- `buffer_holds_every_cell`: replace `rmp6zk-channel-bytes-for-one-cell-less` (the same as `rmp6zj-channel-one-cell-short`) with `rmp6zk-channel-bytes-for-half-of-each-cell`, input `37`.
- `shift_reached`: a new, third line. Ideas: `rmp6zk-hull-low-end-rounds-toward-zero` with input `-1000 5 11`, and `rmp6zk-hull-low-end-of-positives-is-zero` with input `100000 5 11`. MutantKit was started on this proof and stopped before it answered.

Who may sign: a line counts only when the session it names commits it, that session wrote neither the proof nor the code, and it has not signed the theorem already. A new signer brings breaks and words of its own, so it should not reuse these drafts as they are.

Check with `check-signatures.sh --one LINE`, then `check-signatures.sh --twins LINE LINE`, then `make _mutantkit_verdict`. LINE is a line number in `signatures.txt`. Set `MLIR_BIN=/usr/lib/llvm-21/bin OSPREY_PROOF_CLANG=clang-21 MUTANTKIT=$PWD/target/proof/kit`. After each commit delete `target/proof/compiled/signatures/{changes,created,history}`. `compiled-proofs.sh --judge` empties `target/proof/mutantkit`. `compiled-proofs.sh --signed OSPREY target/proof/compiled/ir_lean PROOF` builds the breaks of a compiled proof.
`lines.py` writes signature lines in the right format.
