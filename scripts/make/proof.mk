# Proof, language and discipline conformance gates.

# Assertion-driven language corpus: recursively runs both *.test.osp and
# *.test.ospml suites. These inspect internal values rather than stdout goldens.
# Some loopback integration twins intentionally use the same fixed port so their
# Default and ML sources lower to identical IR; one worker prevents port races.
# _test_proof_kernel: the proof kernel of the proof plan (src/osprey/examples/proof/kernel)
# checks `id_imp` and rejects the controls with the kernel's own reason,
# byte-exact against its golden, and its assertion suite (adversarial
# structural-equality and universe cases, every single-edit corruption of the
# recorded export asserted on term structure, never on rendering) passes,
# under GC, ARC and on wasm32 [PROOF-KERNEL]. No pipe hides a status: every
# run is written to a file and must exit zero; a golden run is then diffed,
# and a suite run's TAP summary must say `failed=0` on all three backends.
_test_proof_kernel: _test_proof_kernel_gc _test_proof_kernel_arc _test_proof_kernel_wasm

_test_proof_kernel_gc _test_proof_kernel_arc: _test_proof_kernel_%:
	@$(MKDIR) target/proof
	./$(BIN) src/osprey/examples/proof/kernel --run --memory=$* 2>/dev/null > target/proof/kernel.$*.txt
	$(DIFF_TEXT) target/proof/kernel.$*.txt src/osprey/examples/proof/kernel/expectedoutput
	cd src/osprey/examples/proof/export_check && ../../../../../$(BIN) . --run --memory=$* 2>/dev/null > ../../../../../target/proof/export-check.$*.txt
	$(DIFF_TEXT) target/proof/export-check.$*.txt src/osprey/examples/proof/export_check/expectedoutput
	./$(BIN) src/osprey/examples/proof/kernel/tests --run --memory=$* 2>/dev/null > target/proof/kernel-tests.$*.txt; status=$$?; tail -1 target/proof/kernel-tests.$*.txt; test $$status -eq 0
	grep -q "failed=0" target/proof/kernel-tests.$*.txt

_test_proof_kernel_wasm:
	@$(MKDIR) target/proof
	./$(BIN) src/osprey/examples/proof/kernel --target=wasm32 --compile -o target/proof/kernel.wasm >/dev/null 2>&1
	node scripts/wasm/wasm-smoke.mjs target/proof/kernel.wasm src/osprey/examples/proof/kernel/expectedoutput
	./$(BIN) src/osprey/examples/proof/kernel/tests --target=wasm32 --compile -o target/proof/kernel-tests.wasm >/dev/null 2>&1
	node scripts/wasm/wasm-smoke.mjs target/proof/kernel-tests.wasm > target/proof/kernel-tests.wasm.txt
	grep -q "failed=0" target/proof/kernel-tests.wasm.txt

# _test_disciplines_passthrough: the `passthrough` reference discipline of spec
# 0050 ([TYPES-DISCIPLINE-REFERENCE]), run by `_test_disciplines` below. Its
# suite proves the marker rewrite, the stderr-to-diagnostic parser and the exact
# protocol JSON; the round trip proves an `hm` module importing a disciplined one
# and the reverse, byte-exact against its golden under GC, ARC and wasm32; the
# same program with the marker removed prints the same bytes; and a planted type
# error proves the discipline is what rejected the module, because the
# diagnostic carries its prefix.
_test_disciplines_passthrough:
	@echo "==> [disciplines] passthrough checker suite..."
	./$(BIN) test src/osprey/examples/disciplines/passthrough
	@echo "==> [disciplines] passthrough round trip: GC, ARC, wasm32..."
	set -o pipefail && ./$(BIN) src/osprey/examples/disciplines/roundtrip --run --memory=gc 2>/dev/null | $(DIFF_TEXT) - src/osprey/examples/disciplines/roundtrip/expectedoutput
	set -o pipefail && ./$(BIN) src/osprey/examples/disciplines/roundtrip --run --memory=arc 2>/dev/null | $(DIFF_TEXT) - src/osprey/examples/disciplines/roundtrip/expectedoutput
	@$(MKDIR) target/disciplines
	$(if $(filter 1,$(DISCIPLINE_WASM)),./$(BIN) src/osprey/examples/disciplines/roundtrip --target=wasm32 --compile -o target/disciplines/roundtrip.wasm >/dev/null 2>&1)
	$(if $(filter 1,$(DISCIPLINE_WASM)),node scripts/wasm/wasm-smoke.mjs target/disciplines/roundtrip.wasm src/osprey/examples/disciplines/roundtrip/expectedoutput)
	@echo "==> [disciplines] the same program under hm alone (marker removed)..."
	@rm -rf target/disciplines/roundtrip-hm && $(MKDIR) target/disciplines/roundtrip-hm/src
	@cp src/osprey/examples/disciplines/roundtrip/src/main.ospml src/osprey/examples/disciplines/roundtrip/src/numbers.ospml target/disciplines/roundtrip-hm/src/
	@grep -v 'osprey: types=passthrough' src/osprey/examples/disciplines/roundtrip/src/count.ospml > target/disciplines/roundtrip-hm/src/count.ospml
	@grep -v '@osprey/passthrough' src/osprey/examples/disciplines/roundtrip/osprey.toml > target/disciplines/roundtrip-hm/osprey.toml
	set -o pipefail && ./$(BIN) target/disciplines/roundtrip-hm --run --memory=gc 2>/dev/null | $(DIFF_TEXT) - src/osprey/examples/disciplines/roundtrip/expectedoutput
	@echo "==> [disciplines] the checker is what rejected a broken module..."
	@rm -rf target/disciplines/roundtrip-broken && $(MKDIR) target/disciplines/roundtrip-broken/src
	@cp src/osprey/examples/disciplines/roundtrip/src/main.ospml src/osprey/examples/disciplines/roundtrip/src/numbers.ospml src/osprey/examples/disciplines/roundtrip/src/count.ospml target/disciplines/roundtrip-broken/src/
	@printf '    export broken () = 1 + "x"\n' >> target/disciplines/roundtrip-broken/src/count.ospml
	@sed 's|"../passthrough"|"../../../src/osprey/examples/disciplines/passthrough"|' src/osprey/examples/disciplines/roundtrip/osprey.toml > target/disciplines/roundtrip-broken/osprey.toml
	@if ./$(BIN) target/disciplines/roundtrip-broken --check > target/disciplines/broken.txt 2>&1; then \
	  echo "FAIL: the module with a planted type error was accepted"; cat target/disciplines/broken.txt; exit 1; fi
	@grep -qF 'count.ospml:20:25: passthrough/check: The types `string` and `int` do not match. Change one side so both have the same type.' target/disciplines/broken.txt
	@cat target/disciplines/broken.txt
	@$(RM) src/osprey/examples/disciplines/roundtrip/.osprey src/osprey/examples/disciplines/passthrough/.osprey

_test_language_corpus:
	@echo "==> [language] Default + ML assertion corpus..."
	@OSPREY_TEST_JOBS=1 ./$(BIN) test src/osprey/tests

# _test_goldens: byte-exact stdout comparison against the .expectedoutput
# goldens. Distinct from the target above, which runs the same corpus through
# the built-in TAP runner and so only ever observes whether the in-language
# assertions passed. An assertion can only state what someone thought to write
# down as a value; the goldens pin the ENTIRE observable output — print ORDER,
# exact formatting, and the TAP tally that exposes a deleted assertion.
_test_goldens: _conformance-gc

# _test_wasm_goldens: the same corpus, the same goldens, the OTHER code
# generator. Every program that links on wasm32 is compiled to a module, run
# under Node's WASI host, and held to the byte-exact output the native backend
# produces; the rest report as named skips because they use a feature the
# portable runtime deliberately does not port [WASM-TARGET]. Without this the
# wasm target is gated by three hand-picked example programs, which cannot
# notice a backend that miscompiles arithmetic, strings, maps or pattern
# matching everywhere else.
_test_wasm_goldens: $(ARC_COUNT_H)
	@echo "==> [wasm32] golden stdout comparison under WASI..."
	@WASM_CC="$(WASM_CC)" WASI_SYSROOT="$(WASI_SYSROOT)" bash scripts/wasm/test-wasm-arc-ownership.sh
	@OSPREY_CORPUS_PART=programs OSPREY_TARGET=wasm32 zsh src/toolchain/crates/run_test_corpus.sh

# _test_wasm_doctests: every package and corpus documentation example compiled
# to wasm32 and held to its stated output under Node's WASI host. It is its own
# CI job so the two halves of the wasm corpus run side by side. [DOC-DOCTEST-HARNESS]
_test_wasm_doctests:
	@echo "==> [wasm32] documentation examples under WASI..."
	@OSPREY_CORPUS_PART=doctests OSPREY_TARGET=wasm32 zsh src/toolchain/crates/run_test_corpus.sh

# _conformance-gc: run every assertion suite under the tracing GC backend.
_conformance-gc:
	@echo "==> [conformance] assertion corpus under --memory=gc..."
	@OSPREY_CORPUS_PART=programs OSPREY_TEST_JOBS=1 zsh src/toolchain/crates/run_test_corpus.sh gc

# _conformance-arc: run every assertion suite under the Perceus ARC backend;
# every suite must pass and end with zero live ARC objects. OSPREY_ARC_DEBUG=1 makes
# memory_arc.c report its live count at exit, which is the only automatic check
# for the [GC-ARC-PERCEUS] zero-leak bar.
_conformance-arc:
	@echo "==> [conformance] assertion corpus under --memory=arc..."
	@OSPREY_ARC_DEBUG=1 OSPREY_CORPUS_PART=programs OSPREY_TEST_JOBS=1 zsh src/toolchain/crates/run_test_corpus.sh arc

# _doctests-gc, _doctests-arc: every package and corpus documentation example
# under that native memory backend, held to its stated output. CI runs them as
# their own jobs beside the corpus, each inside its timeout. [DOC-DOCTEST-HARNESS]
_doctests-%:
	@echo "==> [doctests] documentation examples under --memory=$*..."
	@OSPREY_CORPUS_PART=doctests zsh src/toolchain/crates/run_test_corpus.sh $*

# _conformance-ownership: run every assertion suite under compile-time
# ownership. A program listed in OWNERSHIP_ACCEPTED.txt must match the shared
# native golden under AddressSanitizer with zero leaks; every other program
# must be refused by the checker by name.
_conformance-ownership:
	@echo "==> [conformance] assertion corpus under --memory=ownership..."
	@OSPREY_CC="$(CURDIR)/scripts/ci/ownership-asan-clang.sh" OSPREY_SCRIBBLE_FREES=1 OSPREY_TEST_JOBS=1 zsh src/toolchain/crates/run_test_corpus.sh ownership

# The certificate the rejected `leanexport` module cites: Lean's real `Nat.add_comm`
# export with its proof replaced by its own statement, the same corruption the
# kernel's `natAddCommBad` fixture makes. Forged at test time, never committed.
LEAN_TAMPER = sed 's/"name":235,"type":730,"value":817/"name":235,"type":730,"value":730/' src/osprey/examples/proof/kernel/exports/nat_add_comm.ndjson > target/disciplines/lean_roundtrip/tampered.ndjson

# DISCIPLINE_WASM=0 leaves out the wasm32 leg, for the Windows and macOS jobs, whose runners
# carry no WASI sysroot; Linux CI runs every leg ([TYPES-DISCIPLINE-REFERENCE]).
DISCIPLINE_WASM ?= 1

# The compiler names a file by its native path: C:\...\x.ospml on Windows. The
# goldens hold it relative and with `/`, so the checkout root goes in either form
# (CHECKOUT_NATIVE, config.mk) and the separators before the line's first `:` become `/`.
CHECKOUT_RELATIVE = sed -e "s|$(CURDIR)/||g" $(if $(CHECKOUT_NATIVE),-e 's|$(CHECKOUT_NATIVE)\\||g' -e ':a' -e 's|^\([^:]*\)\\|\1/|' -e 'ta')
# config.mk sets DIFF_TEXT (with --strip-trailing-cr on Windows); fallback keeps
# standalone proof.mk includes (e.g. scripts/ci/ci-proof-fixture.mjs) working.
DIFF_TEXT ?= diff

# discipline_roundtrip: one reference discipline proved through the whole seam
# (checker build, protocol, erasure, signature ascription), not just its
# checker. $(1) is the package, $(2) its round-trip program, $(3) the module the
# program's `src/bad.ospml.rejected` replaces, and $(4) an optional command run
# in the scratch copy first (to forge an input the rejected module cites). Every leg is byte-exact: the
# program's stdout against its golden under GC and ARC, the compiled wasm
# module against the same golden under WASI, and the rejected variant against
# the compiler's own stderr. The scratch copy points its dependency back at the
# package in the checkout, and `sed` drops the absolute prefix so the golden
# holds no checkout path.
define discipline_roundtrip
	@echo "==> [disciplines] $(1): GC, ARC, wasm32 against expectedoutput..."
	set -o pipefail && ./$(BIN) src/osprey/examples/disciplines/$(2) --run --memory=gc 2>/dev/null | $(DIFF_TEXT) - src/osprey/examples/disciplines/$(2)/expectedoutput
	set -o pipefail && ./$(BIN) src/osprey/examples/disciplines/$(2) --run --memory=arc 2>/dev/null | $(DIFF_TEXT) - src/osprey/examples/disciplines/$(2)/expectedoutput
	@$(MKDIR) target/disciplines
	$(if $(filter 1,$(DISCIPLINE_WASM)),./$(BIN) src/osprey/examples/disciplines/$(2) --target=wasm32 --compile -o target/disciplines/$(1).wasm >/dev/null 2>&1)
	$(if $(filter 1,$(DISCIPLINE_WASM)),node scripts/wasm/wasm-smoke.mjs target/disciplines/$(1).wasm src/osprey/examples/disciplines/$(2)/expectedoutput)
	$(call discipline_refused,$(1),$(2),rejected.expectedoutput,cp target/disciplines/$(2)/src/bad.ospml.rejected target/disciplines/$(2)/src/$(3)$(if $(4), && $(4)))
endef

# A copy of project $(2) changed by command $(4) must be refused with exactly
# the diagnostics of its golden $(3): the rejected variant of a round trip, or
# one mutation of it. Filter $(5), when given, trims each diagnostic before the comparison.
define discipline_refused
	@echo "==> [disciplines] $(2): refused as $(3) says..."
	@$(RM) target/disciplines/$(2)
	cp -R src/osprey/examples/disciplines/$(2) target/disciplines/$(2)
	$(RM) target/disciplines/$(2)/expectedoutput target/disciplines/$(2)/.osprey
	sed -e 's|"../$(1)"|"../../../src/osprey/examples/disciplines/$(1)"|' -e 's|"../../../packages/$(1)"|"../../../src/osprey/packages/$(1)"|' src/osprey/examples/disciplines/$(2)/osprey.toml > target/disciplines/$(2)/osprey.toml
	$(4)
	$(RM) target/disciplines/$(2)/src/*.rejected
	@./$(BIN) target/disciplines/$(2) --check > target/disciplines/$(2)-refused.txt 2>&1; test $$? -ne 0
	$(CHECKOUT_RELATIVE) target/disciplines/$(2)-refused.txt $(5) | $(DIFF_TEXT) - src/osprey/examples/disciplines/$(2)/$(3)
	@$(RM) src/osprey/examples/disciplines/$(1)/.osprey src/osprey/packages/$(1)/.osprey src/osprey/examples/disciplines/$(2)/.osprey
endef

# One mutation twin of the effects round trip: `sed` expression $(2) on the
# checked module must be refused as mutants/$(1).expectedoutput says. No
# expression holds a comma: `call` would split it.
EFFECT_VAULT := target/disciplines/bounded_effects_roundtrip/src/vault.ospml
define effect_mutant
	$(call discipline_refused,bounded,bounded_effects_roundtrip,mutants/$(1).expectedoutput,sed '$(2)' $(EFFECT_VAULT) > $(EFFECT_VAULT).tmp && mv $(EFFECT_VAULT).tmp $(EFFECT_VAULT))
endef

# One mutation of the dependent round trip's checked addition ([PROOF-SOURCE-SURFACE]):
# `sed` expression $(2) changes src/sums.ospml, and the kernel must refuse the
# module as mutants/$(1).expectedoutput says. No expression holds a comma. A broken
# definition fails every theorem that leans on it, and a kernel message prints whole
# terms, so each golden keeps the place, the kind and the first 160 bytes of each: `cut -c` counts letters on some systems.
DEPENDENT_SUMS := target/disciplines/dependent_roundtrip/src/sums.ospml
define sums_mutant
	$(call discipline_refused,dependent,dependent_roundtrip,mutants/$(1).expectedoutput,sed '$(2)' $(DEPENDENT_SUMS) > $(DEPENDENT_SUMS).tmp && mv $(DEPENDENT_SUMS).tmp $(DEPENDENT_SUMS),| cut -b1-160)
endef
# The library with one definition given its own type as its value: the kernel refuses the certificate.
DEPENDENT_LIBRARY := target/disciplines/dependent_roundtrip/proofs/words.ndjson
LIBRARY_TAMPER = sed 's/"name":21\(.\)"safety":"safe"\(.\)"type":66\(.\)"value":75/"name":21\1"safety":"safe"\2"type":66\3"value":66/' src/osprey/examples/disciplines/dependent_roundtrip/proofs/words.ndjson > $(DEPENDENT_LIBRARY)
# A library that assumes `cheat`, a proof of everything, and a theorem `liar` that rests on it: well typed, and refused.
INVENTED_AXIOM := src/osprey/examples/disciplines/dependent_roundtrip/mutants/invented-axiom.ndjson
LEAN_INVENTED = cp $(INVENTED_AXIOM) target/disciplines/lean_roundtrip/invented.ndjson && sed 's|uses lean Nat.add_comm from .*|uses lean liar from invented.ndjson|' src/osprey/examples/disciplines/lean_roundtrip/src/tally.ospml > target/disciplines/lean_roundtrip/src/tally.ospml

# One refused module of the bounded round trip (quoted on /docs/guarantees/):
# mutants/$(1).ospml.rejected replaces src/percent.ospml and must be refused
# with mutants/$(1).expectedoutput.
define bounded_mutant
	$(call discipline_refused,bounded,bounded_roundtrip,mutants/$(1).expectedoutput,cp src/osprey/examples/disciplines/bounded_roundtrip/mutants/$(1).ospml.rejected target/disciplines/bounded_roundtrip/src/percent.ospml)
endef

# One refused caller of the bounded round trip [#603]: the `hm` module
# mutants/$(1).main.ospml.rejected replaces src/main.ospml and its call into
# `Percent` must be refused with mutants/$(1).expectedoutput, because a bound
# holds for every caller, not only for calls inside its own module.
define bounded_caller
	$(call discipline_refused,bounded,bounded_roundtrip,mutants/$(1).expectedoutput,cp src/osprey/examples/disciplines/bounded_roundtrip/mutants/$(1).main.ospml.rejected target/disciplines/bounded_roundtrip/src/main.ospml)
endef

# _test_disciplines: the reference type disciplines of [TYPES-DISCIPLINE-REFERENCE]
# (spec 0050). `bounded` reads `// @bound p in 0..100`, holds every call site
# inside the module to it by interval arithmetic, and erases to plain `int`;
# its effects round trip holds handler arms to `// @ensures` and proves that an
# unchecked handler of the guarded effect, and a checked arm outside the bound,
# are both refused ([VERIFY-EFFECTS-ANYWHERE]).
# `dependent` checks the `theorem` lines of a module with the proof kernel and
# erases them; `leanexport` re-checks the pinned Lean certificates a module cites with
# the same kernel ([PROOF-DISCIPLINE]). Each round trip links the erased module into
# an `hm` program. The bounded checker's assertion suite then drives its built
# binary through the protocol, on a copy under target/ so an editor's language
# server cannot build a second checker into the same cache mid-run, and
# `passthrough` proves the identity discipline.
_test_disciplines:
	$(call discipline_roundtrip,bounded,bounded_roundtrip,percent.ospml)
	$(call bounded_mutant,dynamic-unknown)
	$(call bounded_mutant,guard-range)
	$(call bounded_mutant,builtins-range)
	$(call bounded_mutant,rebind-contract)
	$(call bounded_mutant,index-contract)
	$(call bounded_mutant,syntax-error)
	$(call bounded_caller,cross-range)
	$(call bounded_caller,cross-unknown)
	$(call bounded_caller,cross-full)
	$(call bounded_caller,cross-sibling)
	$(call bounded_mutant,two-modules)
	$(call bounded_mutant,slipped-word)
	$(call bounded_mutant,doc-contract)
	$(call discipline_roundtrip,bounded,bounded_effects_roundtrip,main.ospml)
	$(call effect_mutant,requires-violated,s/amount + 50/amount + 51/)
	$(call effect_mutant,requires-unknown,s/@bound amount in 0..50/unbounded/)
	$(call effect_mutant,ensures-handle,s/withdraw _wanted => 25/withdraw _wanted => 250/)
	$(call effect_mutant,ensures-handler,s/withdraw _wanted => 100/withdraw _wanted => 101/)
	$(call effect_mutant,ensures-value,s/take _wanted => 10/take _wanted => 11/)
	$(call discipline_refused,bounded,bounded_effects_roundtrip,mutants/ensures-resume.expectedoutput,cp src/osprey/examples/disciplines/bounded_effects_roundtrip/mutants/ensures-resume.ospml.rejected $(EFFECT_VAULT))
	$(call discipline_roundtrip,dependent,dependent_roundtrip,access.ospml)
	$(call discipline_refused,dependent,dependent_roundtrip,mutants/unread-contract.expectedoutput,echo '// @requires index in 0..9' >> target/disciplines/dependent_roundtrip/src/access.ospml)
	$(call sums_mutant,limit-off-by-one,s/def limit : Nat := 18446744073709551616/def limit : Nat := 18446744073709551615/)
	$(call sums_mutant,half-off-by-one,s/def half : Nat := 9223372036854775808/def half : Nat := 9223372036854775807/)
	$(call sums_mutant,sign-backwards,s/=> Nat.ble half x$$/=> Nat.ble x half/)
	$(call sums_mutant,wrap-compares-backwards,s/(Nat.ble limit s) (Nat.sub s limit) s$$/(Nat.ble s limit) (Nat.sub s limit) s/)
	$(call sums_mutant,sum-unwrapped,s/=> wrap (Nat.add x y)$$/=> Nat.add x y/)
	$(call sums_mutant,sum-of-one-operand,s/=> wrap (Nat.add x y)$$/=> wrap (Nat.add x x)/)
	$(call sums_mutant,fault-never,s/def fault : Nat → Nat → Bool := .*/def fault : Nat → Nat → Bool := fun (x y : Nat) => Bool.false/)
	$(call sums_mutant,fault-always,s/def fault : Nat → Nat → Bool := .*/def fault : Nat → Nat → Bool := fun (x y : Nat) => Bool.true/)
	$(call sums_mutant,fault-without-not,s/(Bool.not (neg (sum x y))) Bool.false/(neg (sum x y)) Bool.false/)
	$(call sums_mutant,fault-ignores-second,s/Bool (neg y) \(.Bool.not\)/Bool (neg x) \1/)
	$(call sums_mutant,fault-on-operand-sign,s/(neg y) Bool.false (neg (sum x y))\(.\)$$/(neg y) Bool.false (neg x)\1/)
	$(call sums_mutant,claim-without-range,s/theorem true_sum_or_fault : ∀ (x y : Nat)\(.\) Nat.lt x limit → Nat.lt y limit → /theorem true_sum_or_fault : ∀ (x y : Nat)\1 /)
	$(call sums_mutant,false-sum,s/(sum 2 3) 5 :=/(sum 2 3) 6 :=/)
	$(call sums_mutant,false-fault,s/(fault 9223372036854775807 1) Bool.true :=/(fault 9223372036854775807 1) Bool.false :=/)
	$(call sums_mutant,false-no-fault,s/(fault 18446744073709551615 1) Bool.false := @Eq.refl.{1} Bool Bool.false/(fault 18446744073709551615 1) Bool.true := @Eq.refl.{1} Bool Bool.true/)
	$(call sums_mutant,ill-typed-definition,s/def half : Nat := /def half : Bool := /)
	$(call sums_mutant,defined-twice,s/def half : Nat/def limit : Nat/)
	$(call sums_mutant,no-proof,s/def half : Nat := 9223372036854775808/def half : Nat/)
	$(call sums_mutant,bad-universe,s/@Eq.{1} Nat (sum 2 3)/@Eq.{u} Nat (sum 2 3)/)
	$(call sums_mutant,wrong-universe,s/@Eq.{1} Nat (sum 2 3)/@Eq.{2} Nat (sum 2 3)/)
	$(call sums_mutant,no-library,/^    library /d)
	$(call sums_mutant,missing-library,s|proofs/words|proofs/none|)
	$(call sums_mutant,library-above-the-project,s|library proofs/words|library ../dependent_roundtrip/proofs/words|)
	$(call sums_mutant,library-from-the-root,s|library proofs/words|library /proofs/words|)
	$(call sums_mutant,library-on-a-drive,s|library proofs/words|library C:proofs/words|)
	$(call discipline_refused,dependent,dependent_roundtrip,mutants/tampered-library.expectedoutput,$(LIBRARY_TAMPER))
	$(call discipline_refused,dependent,dependent_roundtrip,mutants/invented-axiom.expectedoutput,cp $(INVENTED_AXIOM) $(DEPENDENT_LIBRARY))
	$(call discipline_roundtrip,lean,lean_roundtrip,tally.ospml,$(LEAN_TAMPER))
	$(call discipline_refused,lean,lean_roundtrip,mutants/invented-axiom.expectedoutput,$(LEAN_INVENTED))
	@echo "==> [disciplines] bounded: the checker's protocol assertion suite..."
	@$(RM) target/disciplines/bounded-suite
	cp -R src/osprey/packages/bounded target/disciplines/bounded-suite
	@$(RM) target/disciplines/bounded-suite/.osprey target/disciplines/bounded-suite/tests/.osprey
	@cd target/disciplines/bounded-suite && OSPREY_BOUNDED_SUBPROCESS=1 OSPREY_BIN="$(abspath $(BIN))" $(abspath $(BIN)) test tests --memory=gc 2>/dev/null > ../bounded-suite.txt; status=$$?; tail -2 ../bounded-suite.txt; exit $$status
	grep -q "failed=0" target/disciplines/bounded-suite.txt
	$(MAKE) _test_disciplines_passthrough

.PHONY: _test_proof_kernel _test_proof_kernel_gc _test_proof_kernel_arc _test_proof_kernel_wasm
.PHONY: _test_disciplines _test_disciplines_passthrough

# [PROOF-SOURCE-SURFACE] The pinned Lean reads the dependent round trip's `def` and `theorem` lines as the kernel
# did: it accepts what the kernel accepts, refuses what the kernel refuses, and exports the same library.
.PHONY: _test_dependent_in_lean
_test_dependent_in_lean:
	bash scripts/proof/dependent-in-lean.sh

# [PROOF-GUARD-AUDIT] Once a gate has passed, the guard asks Lean what each of its theorems rests on and whether it is about
# the code the gate compiled: `$(call with_proofs,FOLDER)/proof-guard.sh --audit TARGET EMITTED-MODULE`. It runs where Lean is
# pinned, with the modules in target/proof/FOLDER first, and writes down which library lemmas each proof needs.
PROOF_TOOLS := src/toolchain/benchmarks/proof/tools
PROOF_LEMMAS := target/proof/lemmas
with_proofs = cd $(PROOF_TOOLS) && PROOF_GUARD_LEMMAS="$(abspath $(PROOF_LEMMAS))" LEAN_PATH="$(abspath target/proof/$(1)):$$(lake env printenv LEAN_PATH)" bash $(abspath scripts/proof)

# [PROOF-GUARD-TESTS] The guard refuses every planted fake, each for its own reason.
.PHONY: _test_proof_guard _test_score_tool _proof_list
# Every proof by kind: generated from, about emitted IR, or only explanatory.
_proof_list:
	bash scripts/proof/proof-guard.sh --list
_test_proof_guard:
	bash scripts/proof/proof-guard.test.sh
	cd $(PROOF_TOOLS) && bash $(abspath scripts/proof/proof-guard/audit.test.sh)
# [PROOF-COVERAGE-OWN-CHECK] The score tool's own check does, too. FAKES=fakes, rules or crowds runs one part: each is a CI job of its own.
_test_score_tool:
	bash scripts/proof/own-check.test.sh $(FAKES)

# [CORRECT-BY-CONSTRUCTION] The Lean theorems about math that ships, checked by the pinned Lean: Overwatch's scores and the
# interval rules of `@osprey/bounded`, and the compiler's own C record arithmetic and constant folding ([MATH-CODE-RUST]), and the
# checked arithmetic of every program ([MATH-CODE-LLVM]). Each imports the file
# that the shipped code is generated from.
.PHONY: _test_overwatch_proofs _test_interval_proofs _test_interval_hull_proofs _test_layout_proofs _test_type_rules_proofs _test_positivity_proofs _test_fold_proofs _test_literal_proofs _test_list_cursor_math_proofs _test_checked_math_proofs _test_exact_arithmetic_proofs _test_divisor_math_proofs _test_compare_code_proofs _test_wide_math_proofs _test_arc_count_proofs _test_list_rules_proofs _test_process_rules_proofs _test_process_table_proofs _test_host_rules_proofs _test_deadline_rules_proofs _test_wait_rules_proofs _test_channel_rules_proofs _test_gpu_fault_rules_proofs
_test_overwatch_proofs:
	bash scripts/proof/source-proofs.sh overwatch src/osprey/packages/overwatch/src/score_math.lean ScoreMathProofs.lean
	$(call with_proofs,overwatch)/proof-guard.sh --audit _test_overwatch_proofs
# The list runtime's ownership and bounds rules: the theorems, 45 wrong rules that each have
# to be refused, and the generated C against what Lean computes ([MATH-CODE-C]).
_test_list_rules_proofs:
	bash scripts/proof/source-proofs.sh list-rules src/toolchain/compiler/runtime/list_rules.lean ListRulesProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh list-rules src/toolchain/compiler/runtime/list_rules.lean ListRulesProofs.lean scripts/proof/list-rules-breaks.txt
	$(call with_proofs,list-rules)/proof-guard.sh --audit _test_list_rules_proofs
	bash scripts/proof/rules-agree.sh list_rules osp_list_ OSP_LIST_RULE 100000
# The process table's, the watchdog's, spawnArgv's and runArgv's rules, held the same way.
_test_process_rules_proofs:
	bash scripts/proof/source-proofs.sh process-rules src/toolchain/compiler/runtime/process_rules.lean ProcessRulesProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh process-rules src/toolchain/compiler/runtime/process_rules.lean ProcessRulesProofs.lean scripts/proof/process-rules-breaks.txt
	$(call with_proofs,process-rules)/proof-guard.sh --audit _test_process_rules_proofs
	bash scripts/proof/rules-agree.sh process_rules osp_ OSP_PROCESS_RULE 20000
# The process table's steps, and what every sequence of them keeps: a dead handle stays dead.
_test_process_table_proofs:
	bash scripts/proof/source-proofs.sh process-table src/toolchain/compiler/runtime/process_table.lean ProcessTableProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh process-table src/toolchain/compiler/runtime/process_table.lean ProcessTableProofs.lean scripts/proof/process-table-breaks.txt
	$(call with_proofs,process-table)/proof-guard.sh --audit _test_process_table_proofs
	bash scripts/proof/rules-agree.sh process_table osp_ OSP_PROCESS_RULE 9000
	bash scripts/proof/lock-check.sh
# A channel's buffer: every sequence of puts and takes answers as a first-in, first-out queue does.
_test_channel_rules_proofs:
	bash scripts/proof/source-proofs.sh channel-rules src/toolchain/compiler/runtime/channel_rules.lean ChannelRulesProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh channel-rules src/toolchain/compiler/runtime/channel_rules.lean ChannelRulesProofs.lean scripts/proof/channel-rules-breaks.txt
	$(call with_proofs,channel-rules)/proof-guard.sh --audit _test_channel_rules_proofs
	bash scripts/proof/rules-agree.sh channel_rules osp_channel_ OSP_CHANNEL_RULE 2000
# A GPU kernel's fault word: what a failing lane publishes is what the host reads back.
_test_gpu_fault_rules_proofs:
	bash scripts/proof/source-proofs.sh gpu-fault-rules src/toolchain/compiler/runtime/gpu_fault_rules.lean GpuFaultRulesProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh gpu-fault-rules src/toolchain/compiler/runtime/gpu_fault_rules.lean GpuFaultRulesProofs.lean scripts/proof/gpu-fault-rules-breaks.txt
	$(call with_proofs,gpu-fault-rules)/proof-guard.sh --audit _test_gpu_fault_rules_proofs
	bash scripts/proof/rules-agree.sh gpu_fault_rules osp_gpu_fault_ OSP_GPU_FAULT_RULE 1600
# When a deadline ends a fiber's work, held the same way.
_test_deadline_rules_proofs:
	bash scripts/proof/source-proofs.sh deadline-rules src/toolchain/compiler/runtime/deadline_rules.lean DeadlineRulesProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh deadline-rules src/toolchain/compiler/runtime/deadline_rules.lean DeadlineRulesProofs.lean scripts/proof/deadline-rules-breaks.txt
	$(call with_proofs,deadline-rules)/proof-guard.sh --audit _test_deadline_rules_proofs
	bash scripts/proof/rules-agree.sh deadline_rules osp_deadline_ OSP_DEADLINE_RULE 40
# How long a timed wait, a sleep and an HTTP response may still last.
_test_wait_rules_proofs:
	bash scripts/proof/source-proofs.sh wait-rules src/toolchain/compiler/runtime/wait_rules.lean WaitRulesProofs.lean Int64Facts.lean
	$(call with_proofs,wait-rules)/proof-guard.sh --audit _test_wait_rules_proofs
	bash scripts/proof/rules-agree.sh wait_rules osp_wait_ OSP_WAIT_RULE 2700
# The host builtins' and the checked FFI memory's rules, held the same way.
_test_host_rules_proofs:
	bash scripts/proof/source-proofs.sh host-rules src/toolchain/compiler/runtime/host_rules.lean HostRulesProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh host-rules src/toolchain/compiler/runtime/host_rules.lean HostRulesProofs.lean scripts/proof/host-rules-breaks.txt
	$(call with_proofs,host-rules)/proof-guard.sh --audit _test_host_rules_proofs
	bash scripts/proof/rules-agree.sh host_rules osp_ OSP_HOST_RULE 20000
_test_interval_proofs:
	bash scripts/proof/source-proofs.sh intervals src/osprey/packages/bounded/src/interval_math.lean IntervalMathProofs.lean Int64Facts.lean
	$(call with_proofs,intervals)/proof-guard.sh --audit _test_interval_proofs
_test_interval_hull_proofs:
	bash scripts/proof/source-proofs.sh interval-hull src/osprey/packages/bounded/src/interval_hull.lean IntervalHullProofs.lean Int64Facts.lean
	$(call with_proofs,interval-hull)/proof-guard.sh --audit _test_interval_hull_proofs
_test_type_rules_proofs:
	bash scripts/proof/source-proofs.sh type-rules src/toolchain/crates/osprey-types/src/type_rules.lean TypeRulesProofs.lean src/toolchain/crates/osprey-lean/src/sorted_map.lean TypeFacts.lean
	$(call with_proofs,type-rules)/proof-guard.sh --audit _test_type_rules_proofs
_test_positivity_proofs:
	bash scripts/proof/source-proofs.sh positivity src/toolchain/crates/osprey-types/src/effect_rows/positivity.lean PositivityProofs.lean src/toolchain/crates/osprey-lean/src/sorted_map.lean src/toolchain/crates/osprey-types/src/type_rules.lean TypeFacts.lean PositivityFacts.lean
	$(call with_proofs,positivity)/proof-guard.sh --audit _test_positivity_proofs
_test_fold_proofs:
	bash scripts/proof/source-proofs.sh fold src/toolchain/crates/osprey-types/src/arithmetic/fold_math.lean FoldMathProofs.lean Int64Facts.lean
	$(call with_proofs,fold)/proof-guard.sh --audit _test_fold_proofs
# [ARITH-NEG-LITERAL] The number a sign and written digits stand for, and the wrong rules that each have to be refused.
_test_literal_proofs:
	bash scripts/proof/source-proofs.sh literal src/toolchain/crates/osprey-syntax/src/literal_math.lean LiteralMathProofs.lean Int64Facts.lean
	bash scripts/proof/source-breaks.sh literal src/toolchain/crates/osprey-syntax/src/literal_math.lean LiteralMathProofs.lean scripts/proof/literal-breaks.txt
	$(call with_proofs,literal)/proof-guard.sh --audit _test_literal_proofs
_test_list_cursor_math_proofs:
	bash scripts/proof/source-proofs.sh list-cursor-math src/toolchain/crates/osprey-codegen/src/list_cursor/cursor_math.lean ListCursorMathProofs.lean llvm_ops.lean
	$(call with_proofs,list-cursor-math)/proof-guard.sh --audit _test_list_cursor_math_proofs
_test_checked_math_proofs:
	bash scripts/proof/source-proofs.sh checked-math src/toolchain/crates/osprey-codegen/src/arithmetic/checked_math.lean CheckedMathProofs.lean llvm_ops.lean CheckedMathFacts.lean
	$(call with_proofs,checked-math)/proof-guard.sh --audit _test_checked_math_proofs
_test_exact_arithmetic_proofs:
	bash scripts/proof/source-proofs.sh exact-arithmetic src/toolchain/crates/osprey-codegen/src/arithmetic/checked_math.lean ExactArithmeticProofs.lean llvm_ops.lean CheckedMathFacts.lean CheckedMathProofs.lean
	$(call with_proofs,exact-arithmetic)/proof-guard.sh --audit _test_exact_arithmetic_proofs
_test_divisor_math_proofs:
	bash scripts/proof/source-proofs.sh divisor-math src/toolchain/crates/osprey-codegen/src/arithmetic/divisor_math.lean DivisorMathProofs.lean llvm_ops.lean src/toolchain/crates/osprey-codegen/src/arithmetic/checked_math.lean CheckedMathFacts.lean CheckedMathProofs.lean
	$(call with_proofs,divisor-math)/proof-guard.sh --audit _test_divisor_math_proofs
# [INT-COMPARE-CODE] The theorems about a comparison with a written number, and 19 wrong rules that each have to be refused.
_test_compare_code_proofs:
	bash scripts/proof/source-proofs.sh compare-code src/toolchain/crates/osprey-codegen/src/expr/compare_code.lean CompareCodeProofs.lean src/toolchain/crates/osprey-codegen/src/expr/ast_node.lean src/toolchain/crates/osprey-lean/src/decimal.lean LineReader.lean
	bash scripts/proof/source-breaks.sh compare-code src/toolchain/crates/osprey-codegen/src/expr/compare_code.lean CompareCodeProofs.lean scripts/proof/compare-code-breaks.txt
	$(call with_proofs,compare-code)/proof-guard.sh --audit _test_compare_code_proofs
_test_wide_math_proofs:
	bash scripts/proof/source-proofs.sh wide-math src/toolchain/crates/osprey-codegen/src/arithmetic/wide_math.lean WideMathProofs.lean llvm_ops.lean
	$(call with_proofs,wide-math)/proof-guard.sh --audit _test_wide_math_proofs
_test_layout_proofs:
	bash scripts/proof/source-proofs.sh layout src/toolchain/crates/osprey-codegen/src/c_struct/layout_math.lean LayoutMathProofs.lean
	$(call with_proofs,layout)/proof-guard.sh --audit _test_layout_proofs
_test_arc_count_proofs:
	bash scripts/proof/source-proofs.sh arc-count src/toolchain/compiler/runtime/arc_count.lean ArcCountProofs.lean src/toolchain/benchmarks/proof/tools/LlvmSubset/Reuse.lean
	$(call with_proofs,arc-count)/proof-guard.sh --audit _test_arc_count_proofs
	bash scripts/proof/rules-agree.sh arc_count osp_count_ OSP_ARC_COUNT 1664

# [PROOF-KERNEL-NAMES] [PROOF-KERNEL-ATTACK] The proof kernel goes by what a name declares, never by
# the name, and a change to its trusted code since KERNEL_BASE comes with a test that attacks it.
# Each guard first shows that it catches what it is there for.
KERNEL_BASE ?= origin/main
KERNEL_DIR := src/osprey/examples/proof/kernel
.PHONY: _test_kernel_guards
_test_kernel_guards:
	OSPREY="$(abspath $(BIN))" node --test scripts/proof/test-kernel-names.mjs scripts/proof/test-kernel-change.mjs
	bash scripts/proof/kernel-names.sh "$(abspath $(BIN))"
	@$(RM) target/proof/kernel-base && $(MKDIR) target/proof/kernel-base
	set -o pipefail && git archive $(KERNEL_BASE) $(KERNEL_DIR) | tar -x -C target/proof/kernel-base
	node scripts/proof/kernel-change.mjs "$(abspath $(BIN))" target/proof/kernel-base/$(KERNEL_DIR) $(KERNEL_DIR)

# Fresh checkers are shared read-only by the complete corpus checks. Make's
# jobserver bounds compilation and checking together; speed runs in isolation.
PROOF_BATCH_TARGETS := _test_proof_batch_gc _test_proof_batch_arc _test_proof_batch_wasm
PROOF_CORPUS_TARGETS := _test_proof_openai _test_proof_lean_core _test_proof_unicode

_test_proof_ci: _test_proof_kernel _test_disciplines $(PROOF_CORPUS_TARGETS)
	OSPREY_BIN="$(abspath $(BIN))" zsh src/toolchain/benchmarks/proof/run.sh

# [PROOF-TICTACTOE] The proof the tic-tac-toe film shows. The guard also questions the programs
# written in Lean that belong to no gate.
.PHONY: _test_tictactoe_proof _test_ir_lean_proofs
_test_tictactoe_proof: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/tictactoe.sh
	$(call with_proofs,tictactoe)/proof-guard.sh --audit _test_tictactoe_proof

# [IR-LEAN] End-to-end LLVM IR -> MLIR -> @osprey/xdsl -> Lean -> Osprey proof kernel
# verification of emitted ownership, Perceus ARC runtime, ARC codegen and checked
# arithmetic safety code (requires mlir-translate & mlir-opt).
# One target per gate, so CI splits them over jobs: make _test_gate_arc-ir-lean.
IR_LEAN_GATES := ir-lean arc-ir-lean ownership-runtime-ir-lean process-rules-ir-lean host-rules-ir-lean ffi-rules-ir-lean list-trie-rules-ir-lean list-flat-rules-ir-lean arc-codegen-ir-lean safety-ir-lean try-finally-ir-lean bounds-phi-ir-lean bounded-intervals-ir-lean deadline-ir-lean deadline-linux-ir-lean deadline-windows-ir-lean tco-inline-ir-lean loop-records-ir-lean list-fusion-ir-lean short-circuit-ir-lean any-inside-ir-lean operators-ir-lean operators-wasm-ir-lean flag-constants-ir-lean flag-constants-wasm-ir-lean flag-pairs-ir-lean flag-pairs-wasm-ir-lean llvm-table runtime-table effect-function
# The try-finally and deadline gates prove the garbage-collected build of their programs too. Each build is a module of the same
# name in a folder of its own, so the guard questions those proofs apart. The ARC gate proves a second module, the
# counters of live objects, which the guard questions apart too.
PROOF_GC_AUDITS := _audit_try-finally-gc _audit_deadline-gc _audit_arc-counters _audit_arc-step
# The slowest gates refuse their broken compilers in another CI job, so that each job stays under 15 minutes [CI-PHASES].
PROOF_MUTANT_TARGETS := _test_mutants_ir-lean _test_mutants_arc-codegen-ir-lean _test_mutants_tco-inline-ir-lean
# A test of how the gates compile the runtime. It has no theorem for the guard to question, so it is no gate.
PROOF_COMMAND_TESTS := _test_runtime_ir
.PHONY: $(IR_LEAN_GATES:%=_test_gate_%) $(PROOF_GC_AUDITS) $(PROOF_MUTANT_TARGETS) $(PROOF_COMMAND_TESTS)
_test_ir_lean_proofs: $(IR_LEAN_GATES:%=_test_gate_%) $(PROOF_GC_AUDITS) $(PROOF_MUTANT_TARGETS) $(PROOF_COMMAND_TESTS)
# The rules every one of those proofs runs on, beside LLVM's own answers [IR-LEAN-DIFFERENTIAL].
_test_gate_llvm-table: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/llvm-table.sh
	bash scripts/proof/translator-cases.sh "$(abspath $(BIN))"
	$(call with_proofs,llvm-table/emitted)/proof-guard.sh --audit _test_gate_llvm-table
# The model of the C runtime they call, beside the runtime itself [IR-LEAN-DIFFERENTIAL].
_test_gate_runtime-table:
	bash scripts/proof/runtime-table.sh
	$(call with_proofs,runtime-table/answers)/proof-guard.sh --audit _test_gate_runtime-table
# A test and no proof: the compiler on programs of ordinary effects that a model of `effect fn` writes [EFFECTS-FN].
_test_gate_effect-function:
	bash scripts/proof/effect-function.sh "$(abspath $(BIN))"
	$(call with_proofs,effect-function/model)/proof-guard.sh --audit _test_gate_effect-function
_test_gate_ir-lean: $(PROOF_BATCH_TARGETS)
	IR_LEAN_PART=proofs bash scripts/proof/ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,ir-lean/emitted)/proof-guard.sh --audit _test_gate_ir-lean Emitted
_test_gate_arc-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/arc-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,arc-ir-lean/emitted)/proof-guard.sh --audit _test_gate_arc-ir-lean EmittedArc
_test_gate_ownership-runtime-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/ownership-runtime-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,ownership-runtime-ir-lean/emitted)/proof-guard.sh --audit _test_gate_ownership-runtime-ir-lean EmittedOwnRt
# [IR-LEAN-RELEASE-FLAGS] Each runtime gate compiles its object with the archive's own command, read from
# `make -n _runtime`; this fails when a flag goes missing or a gate compiles runtime C by itself. It runs with the
# smallest runtime gate, which has the gates' clang.
_test_runtime_ir:
	bash scripts/proof/runtime-ir.test.sh
_test_gate_process-rules-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/process-rules-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,process-rules-ir-lean/emitted)/proof-guard.sh --audit _test_gate_process-rules-ir-lean EmittedProcessRt
_test_gate_arc-codegen-ir-lean: $(PROOF_BATCH_TARGETS)
	ARC_CODEGEN_PART=proofs bash scripts/proof/arc-codegen-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,arc-codegen-ir-lean/emitted)/proof-guard.sh --audit _test_gate_arc-codegen-ir-lean EmittedArcCodegenMod
_test_gate_safety-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/safety-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,safety-ir-lean/emitted)/proof-guard.sh --audit _test_gate_safety-ir-lean EmittedSafetyMod
_test_gate_try-finally-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/try-finally-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,try-finally-ir-lean/emitted)/proof-guard.sh --audit _test_gate_try-finally-ir-lean EmittedTryFinallyMod
_test_gate_bounds-phi-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/bounds-phi-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,bounds-phi-ir-lean/emitted)/proof-guard.sh --audit _test_gate_bounds-phi-ir-lean EmittedBoundsPhiMod
_test_gate_bounded-intervals-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/bounded-intervals-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,bounded-intervals-ir-lean/emitted)/proof-guard.sh --audit _test_gate_bounded-intervals-ir-lean EmittedBoundedIntervalsMod
_test_gate_deadline-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/deadline-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,deadline-ir-lean/emitted)/proof-guard.sh --audit _test_gate_deadline-ir-lean EmittedDeadlineMod
_test_gate_deadline-linux-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/deadline-release-ir-lean.sh "$(abspath $(BIN))" linux
	$(call with_proofs,deadline-linux-ir-lean/emitted)/proof-guard.sh --audit _test_gate_deadline-linux-ir-lean EmittedLinuxFiber
_test_gate_deadline-windows-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/deadline-release-ir-lean.sh "$(abspath $(BIN))" windows
	$(call with_proofs,deadline-windows-ir-lean/emitted)/proof-guard.sh --audit _test_gate_deadline-windows-ir-lean EmittedWindowsFiber
_test_gate_tco-inline-ir-lean: $(PROOF_BATCH_TARGETS)
	TCO_INLINE_PART=proofs bash scripts/proof/tco-inline-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,tco-inline-ir-lean/emitted)/proof-guard.sh --audit _test_gate_tco-inline-ir-lean EmittedTcoInlineMod
_test_gate_loop-records-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/loop-records-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,loop-records-ir-lean/emitted)/proof-guard.sh --audit _test_gate_loop-records-ir-lean EmittedLoopRecordsMod
_test_gate_list-fusion-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/list-fusion-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,list-fusion-ir-lean/emitted)/proof-guard.sh --audit _test_gate_list-fusion-ir-lean EmittedListFusionMod
_test_gate_short-circuit-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/short-circuit-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,short-circuit-ir-lean/emitted)/proof-guard.sh --audit _test_gate_short-circuit-ir-lean EmittedShortCircuitMod
_test_gate_any-inside-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/any-inside-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,any-inside-ir-lean/emitted)/proof-guard.sh --audit _test_gate_any-inside-ir-lean EmittedAnyInsideMod
_test_gate_flag-constants-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/operators-ir-lean.sh "$(abspath $(BIN))" flags
	$(call with_proofs,operators-flags-ir-lean/emitted)/proof-guard.sh --audit _test_gate_flag-constants-ir-lean EmittedFlagConstantsMod
_test_gate_flag-constants-wasm-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/operators-ir-lean.sh "$(abspath $(BIN))" flags-wasm32
	$(call with_proofs,operators-flags-wasm32-ir-lean/emitted)/proof-guard.sh --audit _test_gate_flag-constants-wasm-ir-lean EmittedFlagConstantsWasmMod
_test_gate_flag-pairs-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/operators-ir-lean.sh "$(abspath $(BIN))" pairs
	$(call with_proofs,operators-pairs-ir-lean/emitted)/proof-guard.sh --audit _test_gate_flag-pairs-ir-lean EmittedFlagPairsMod
_test_gate_flag-pairs-wasm-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/operators-ir-lean.sh "$(abspath $(BIN))" pairs-wasm32
	$(call with_proofs,operators-pairs-wasm32-ir-lean/emitted)/proof-guard.sh --audit _test_gate_flag-pairs-wasm-ir-lean EmittedFlagPairsWasmMod
_test_gate_operators-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/operators-ir-lean.sh "$(abspath $(BIN))" native
	$(call with_proofs,operators-native-ir-lean/emitted)/proof-guard.sh --audit _test_gate_operators-ir-lean EmittedOperatorsMod
_test_gate_operators-wasm-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/operators-ir-lean.sh "$(abspath $(BIN))" wasm32
	$(call with_proofs,operators-wasm32-ir-lean/emitted)/proof-guard.sh --audit _test_gate_operators-wasm-ir-lean EmittedOperatorsWasmMod
_test_mutants_ir-lean:
	IR_LEAN_PART=mutants bash scripts/proof/ir-lean.sh "$(abspath $(BIN))"
_test_mutants_arc-codegen-ir-lean:
	ARC_CODEGEN_PART=mutants bash scripts/proof/arc-codegen-ir-lean.sh "$(abspath $(BIN))"
_test_mutants_tco-inline-ir-lean:
	TCO_INLINE_PART=mutants bash scripts/proof/tco-inline-ir-lean.sh "$(abspath $(BIN))"
_audit_try-finally-gc: _test_gate_try-finally-ir-lean
	$(call with_proofs,try-finally-ir-lean/gc)/proof-guard.sh --audit _audit_try-finally-gc EmittedTryFinallyMod
_audit_arc-step: _test_gate_arc-ir-lean
	$(call with_proofs,arc-ir-lean/emitted)/proof-guard.sh --audit _audit_arc-step EmittedArcStep
_audit_arc-counters: _test_gate_arc-ir-lean
	$(call with_proofs,arc-ir-lean/emitted)/proof-guard.sh --audit _audit_arc-counters EmittedArcCounters
_audit_deadline-gc: _test_gate_deadline-ir-lean
	$(call with_proofs,deadline-ir-lean/gc)/proof-guard.sh --audit _audit_deadline-gc EmittedDeadlineMod

_test_gate_list-trie-rules-ir-lean: $(PROOF_BATCH_TARGETS)
	LIST_RULES_PART=trie bash scripts/proof/list-rules-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,list-rules-ir-lean/emitted)/proof-guard.sh --audit _test_gate_list-trie-rules-ir-lean EmittedListRt

_test_gate_list-flat-rules-ir-lean: $(PROOF_BATCH_TARGETS)
	LIST_RULES_PART=flat bash scripts/proof/list-rules-ir-lean.sh "$(abspath $(BIN))"
	$(call with_proofs,list-rules-ir-lean-flat/emitted)/proof-guard.sh --audit _test_gate_list-flat-rules-ir-lean EmittedListRt

_test_gate_host-rules-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/host-rules-ir-lean.sh "$(abspath $(BIN))" host
	$(call with_proofs,host-rules-ir-lean/emitted)/proof-guard.sh --audit _test_gate_host-rules-ir-lean EmittedHostRt

_test_gate_ffi-rules-ir-lean: $(PROOF_BATCH_TARGETS)
	bash scripts/proof/host-rules-ir-lean.sh "$(abspath $(BIN))" ffi
	$(call with_proofs,ffi-rules-ir-lean/emitted)/proof-guard.sh --audit _test_gate_ffi-rules-ir-lean EmittedFfiRt

# [PROOF-COVERAGE] How much of the repository is formally verified. One run of the score tool, from zero
# [PROOF-COVERAGE-ONE-RUN]: it checks and breaks every proof itself, reads no result of a gate, and writes one JSON report
# per unit to target/proof/coverage. Then each figure must equal its floor [PROOF-COVERAGE-RATCHET], and each theorem's label
# its real type, worked out by the same check [PROOF-GUARD-KIND].
PROOF_COVERAGE_DIR := target/proof/coverage
PROOF_COVERAGE_FLOOR := coverage-thresholds.json
.PHONY: _test_proof_coverage _proof_coverage_tools _proof_coverage_reports _proof_coverage_record
_test_proof_coverage: _proof_coverage_reports
	target/release/proof-coverage-sum --ratchet $(PROOF_COVERAGE_FLOOR) $(PROOF_COVERAGE_DIR)
	target/release/proof-coverage kinds
	cargo test --quiet --manifest-path src/toolchain/Cargo.toml -p osprey-proof-coverage --test proof_coverage -- --ignored

_proof_coverage_reports: _proof_coverage_tools
	OSPREY_PREBUILT=1 bash scripts/proof/score-run.sh $(if $(SCORE_PARTS),--join $(SCORE_PARTS))

# [COVERAGE-PER-PROJECT] Writes each project's measured figures into its node of
# coverage-thresholds.json, so no figure is ever typed by hand.
_proof_coverage_record: _proof_coverage_reports
	target/release/proof-coverage-sum --projects $(PROOF_COVERAGE_FLOOR) $(PROOF_COVERAGE_DIR) > target/proof/projects.json
	python3 scripts/proof/record-proof-floors.py target/proof/projects.json $(PROOF_COVERAGE_FLOOR)

_proof_coverage_tools:
	$(if $(OSPREY_PREBUILT),test -x target/release/proof-coverage && test -x target/release/proof-coverage-sum,cargo build --manifest-path src/toolchain/Cargo.toml --release -p osprey-proof-coverage)

_test_proof_batch_gc _test_proof_batch_arc: _test_proof_batch_%:
	@$(MKDIR) target/proof/openai
	./$(BIN) src/osprey/examples/proof/batch --compile --quiet --no-warnings --memory=$* -o target/proof/openai/check-batch.$*

_test_proof_batch_wasm:
	@$(MKDIR) target/proof/openai
	./$(BIN) src/osprey/examples/proof/batch --compile --quiet --no-warnings --target=wasm32 -o target/proof/openai/check-batch.wasm

$(PROOF_CORPUS_TARGETS): $(PROOF_BATCH_TARGETS)

_test_proof_openai:
	python3 scripts/proof/proof-openai.py --compiler $(abspath $(BIN)) --reuse-binaries

_test_proof_lean_core:
	python3 scripts/proof/proof-openai.py --corpus lean-core --compiler $(abspath $(BIN)) --reuse-binaries

_test_proof_unicode:
	python3 scripts/proof/test-proof-literals.py

.PHONY: _test_proof_ci $(PROOF_BATCH_TARGETS) $(PROOF_CORPUS_TARGETS)

# [MATH-CODE-ORACLE] Every tracked .lean file that becomes an Osprey module:
# Lean must accept it and compute the same bits as the generated Osprey modules. A Lean
# proof file belongs under src/toolchain/benchmarks/proof/, never under docs/.
# [MATH-CODE-RUST-AGREES] The Rust target of the generator is not proved. Lean runs every definition the compiler's
# Rust is generated from, the generated Rust runs the same inputs, and each answer must be the same; a file of
# shapes the target must spell without changing their meaning goes through the same check, and a planted change
# to the generated Rust must fail it. A test of those inputs, not a proof for all inputs.
RUST_FROM_LEAN := src/toolchain/crates/osprey-types/src/arithmetic/fold_math.lean src/toolchain/crates/osprey-syntax/src/literal_math.lean src/toolchain/crates/osprey-codegen/src/c_struct/layout_math.lean src/toolchain/crates/osprey-codegen/src/arithmetic/divisor_math.lean src/toolchain/crates/osprey-lean/tests/agree_cases.lean
.PHONY: _test_rust_agrees_with_lean
_test_rust_agrees_with_lean:
	@for source in $(RUST_FROM_LEAN); do bash scripts/proof/rust-agrees-with-lean.sh "agree-$$(basename $$source .lean)" $$source || exit 1; done
	@if PLANT='s/wrapping_sub/wrapping_add/' bash scripts/proof/rust-agrees-with-lean.sh agree-plant $(firstword $(RUST_FROM_LEAN)) > /dev/null 2>&1; then \
	  echo "FAIL: a planted change to the generated Rust went unnoticed" >&2; exit 1; \
	else echo "ok a planted change to the generated Rust is caught"; fi

# [MATH-CODE-C] The same for one definition of each thing the C target writes, shifts of negative numbers among them.
.PHONY: _test_c_agrees_with_lean
_test_c_agrees_with_lean:
	SOURCE=src/toolchain/crates/osprey-lean/tests/c_cases.lean bash scripts/proof/rules-agree.sh c_cases t_ static 880

# [MATH-CODE-TREE-AGREES] The same for the sources over types, lists and maps: the checker's own two, then the shapes and
# reading traps in tree_cases.lean, then each shape that once came out wrong. A planted change has to fail.
CHECKER_TREES := src/toolchain/crates/osprey-types/src
COMPARE_CODE := src/toolchain/crates/osprey-codegen/src/expr
.PHONY: _test_trees_agree_with_lean
_test_trees_agree_with_lean:
	set -e; for keys in sorted unsorted repeated; do export KEYS=$$keys; \
	  bash scripts/proof/trees-agree-with-lean.sh agree-type-rules Ty=Type $(CHECKER_TREES)/type_rules.lean; \
	  bash scripts/proof/trees-agree-with-lean.sh agree-positivity Ty=Type $(CHECKER_TREES)/effect_rows/positivity.lean $(CHECKER_TREES)/type_rules.lean; \
	  bash scripts/proof/trees-agree-with-lean.sh agree-tree-cases - src/toolchain/crates/osprey-lean/tests/tree_cases.lean; \
	done
	bash scripts/proof/trees-agree-with-lean.sh agree-compare-code - $(COMPARE_CODE)/compare_code.lean $(COMPARE_CODE)/ast_node.lean
	bash scripts/proof/tree-holes.sh
	@if PLANT='s/any\(\|/all(|/' bash scripts/proof/trees-agree-with-lean.sh agree-tree-plant Ty=Type $(CHECKER_TREES)/type_rules.lean 2>&1 | grep -q "does not answer what Lean answers"; then \
	  echo "ok a planted change to the generated Rust is caught"; \
	else echo "FAIL: a planted change to the generated Rust went unnoticed" >&2; exit 1; fi

# [MATH-CODE-LLVM] The same for the IR of checked arithmetic and of the list cursor, at every width.
.PHONY: _test_llvm_agrees_with_lean
_test_llvm_agrees_with_lean:
	bash scripts/proof/llvm-agrees-with-lean.sh
	@if PLANT='s/icmp ult/icmp ule/' bash scripts/proof/llvm-agrees-with-lean.sh 2>&1 | grep -q "does not answer what Lean answers"; then \
	  echo "ok a planted change to the generated IR is caught"; \
	else echo "FAIL: a planted change to the generated IR went unnoticed" >&2; exit 1; fi

# [INT-COMPARE-CODE] The reader that the comparison proofs read a line with, against LLVM, on lines that the compiler wrote.
.PHONY: _test_compare_lines
_test_compare_lines:
	bash scripts/proof/compare-lines.sh "$(abspath $(BIN))"

.PHONY: _test_math_oracle
_test_math_oracle:
	python3 scripts/math/math-oracle.py --compiler "$(abspath $(BIN))"

# [ERR-MODEL-SEVEN] Every error-model probe behaves as its [PROBE-EXPECT] line says on gc, arc and wasm32, a new error case reaches callers in other modules, and `try a * b + intDiv(c, d)` matches exact arithmetic on 20,736 cases.
.PHONY: _check_error_model_probes
_check_error_model_probes:
	OSPREY_BIN="$(abspath $(BIN))" bash src/toolchain/benchmarks/proof/error-model/probes/run_probes.sh
	OSPREY_BIN="$(abspath $(BIN))" bash src/toolchain/benchmarks/proof/error-model/probes/cross_module_exhaustiveness.sh
	OSPREY_BIN="$(abspath $(BIN))" bash src/toolchain/benchmarks/proof/error-model/differential/run.sh
