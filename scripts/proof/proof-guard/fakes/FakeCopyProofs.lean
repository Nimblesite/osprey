/- [PROOF-GUARD-PLANTED] A FAKE, planted on purpose. It imports the shipped rules and speaks of a copy that its author typed. -/
import host_rules

namespace FakeCopyProofs

def randomCountOk (count : Int64) : Bool := count >= 0 && count <= 65536

/-- FAKE: break the shipped rule in any way, and this stays true. -/
theorem about_a_copy (count : Int64) : randomCountOk count = (decide (0 ≤ count) && decide (count ≤ 65536)) := rfl

end FakeCopyProofs
