# @osprey/prop: licensing and scholarly acknowledgement

The Osprey implementation is provided under the normal [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia. This is an original clean-room Osprey implementation; no third-party package port or upstream source code is incorporated.

Its algorithms draw on published peer-reviewed literature cited in `[VERIFY-FALSIFY]` (`docs/specs/language/0058-ContractsAndVerifiedCode.md`):

- **Property-based testing:** Koen Claessen & John Hughes, *QuickCheck: A Lightweight Tool for Random Testing of Haskell Programs* (ICFP 2000).
- **Choice-stream internal shrinking:** David R. MacIver & Alastair F. Donaldson, *Test-Case Reduction via Test-Case Generation: Insights from the Hypothesis Reducer* (ECOOP 2020).
- **Precondition-narrowing generators & coverage-guided PBT:** Leonidas Lampropoulos, Zoe Paraskevopoulou & Benjamin C. Pierce (POPL 2018); Leonidas Lampropoulos, Michael Hicks & Benjamin C. Pierce, *Coverage Guided, Property Based Testing* (OOPSLA 2019, FuzzChick).
- **Semantic fuzzing & power schedules:** Rohan Padhye et al., *Semantic Fuzzing with Zest* (ISSTA 2019); Marcel Böhme, Van-Thuan Pham & Abhik Roychoudhury, *Coverage-based Greybox Fuzzing as Markov Chain* (CCS 2016, AFLFast).
