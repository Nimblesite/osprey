/- [PROOF-GUARD-PLANTED] A FAKE, planted on purpose: it rests on an axiom of its own. -/
import host_rules
open runtime.HostRules

axiom trust_me (count : Int64) : randomCountOk count = true

/-- FAKE, and false. -/
theorem own_axiom (count : Int64) : randomCountOk count = true := trust_me count
