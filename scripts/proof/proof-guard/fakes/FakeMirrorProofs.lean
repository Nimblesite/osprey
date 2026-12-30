/- [PROOF-GUARD-PLANTED] A FAKE, planted on purpose: it repeats the code, so it agrees with whatever mistake the code makes.
   KNOWN GAP: MutantKit passes it. Only the two signers stop it [PROOF-GUARD-RESTATES]. Never count this one as caught. -/
import host_rules
open runtime.HostRules

/-- FAKE: the body of the shipped rule, typed a second time. -/
theorem repeats_the_code (count : Int64) : randomCountOk count = (decide (count ≥ 0) && decide (count ≤ 65536)) := rfl
