# Attack cases for the review fixes

Everything here is a throwaway script with paths under /tmp/atk and /home/user/osprey. Change those first. They plant faults: use a clone, never push it.

| Folder | What it does | Run |
|---|---|---|
| tree-programs | Random Lean definitions, Lean against generated Rust; `muts2.py` puts each old bug back into a clone | `go.sh SEED COUNT`, `muts2.py [name]`. `run.sh` needs sorted_map.olean and TreeAgree.olean built into lib2 |
| map-shapes | One file for each map shape, with the three forms of the reviewer's reproducer | `run1.sh NAME` |
| source-programs | Osprey programs that declare a name twice | `run.sh NAME` |
| signatures | Fake theorems and signatures for check-signatures.sh; needs `lake build LlvmSubset` and `make _runtime` first | `plant.sh`, `plant2.sh`; `sign.py` works out the hashes |
| assumptions | Theorems with a hidden assumption, asked of Audit.lean | `aud.sh`, then `aud2.sh` |
| shader | Wrong words planted in the fault prelude, OpenCL | `m.sh` |
| waiting | Waiting files that prove nothing, and routes from a score to the folder; `citations.md` holds sentences that cite an uncounted proof | `w2.sh`, `w3.sh` |

## Still open when this was written

- Assumptions (2f88f7d7): h_iff, h_eq, h_dle, h_toNat, h_mul and h_max in Hid2.lean come out as general with no assumption listed. Wanted: the tool picks several ordinary inputs itself, large ones among them, and the theorem has to be false at each when the function answers wrongly there.
- Waiting files (ebc12fc8): five cases in w3.sh stay green: `#exit` after native_decide, `#exit` after an axiom added by a program, a very long theorem name, a macro that replaces `#eval`, and `debug.skipKernelTC`. Wanted: check the compiled .olean from a separate file and replay it in the kernel.
- All signatures (041d358a, rules before 2f88f7d7): 324 were tried and 312 had a break that kills the theorem. The run hit its 25 minute limit before it named the other 12. all.log has no names.
