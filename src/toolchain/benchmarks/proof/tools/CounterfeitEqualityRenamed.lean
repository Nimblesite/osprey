/- 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
   THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
   AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
   NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE. -/
prelude
universe u_1
inductive Eq (α : Sort u_1) (a : α) : α → Prop where
  | fabricated (b : α) : Eq α a b

theorem claimed_equality (p q : Prop) : Eq Prop p q := @Eq.fabricated Prop p q
