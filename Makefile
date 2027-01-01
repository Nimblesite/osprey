# Build from the repository root. See docs/contributing/repository-map.md.
# This file holds the repository-wide targets. Every other public target lives
# in a folder Makefile, one folder per area, as docs/book/Makefile does: the platform folders macos/, windows/, ios/
# and android/ (every app, its tests in <platform>/tests/), tests/ (host-free), src/osprey/packages/, src/osprey/tests/hunt/, src/toolchain/vscode-extension/, src/toolchain/website/, src/toolchain/benchmarks/ and
# src/osprey/examples/proof/. A folder Makefile defines each of its targets once and runs it
# from here through scripts/make/forward.mk; the included fragments hold the configuration and shared private steps. Keep `NAME := value` lines in the
# fragments: those panels list them as targets.
.DEFAULT_GOAL := build

include scripts/make/config.mk
include scripts/make/runtime.mk
include scripts/make/tests.mk
include scripts/make/duplication.mk
include scripts/make/proof.mk
include scripts/make/ci-bins.mk
include scripts/make/apps.mk
include scripts/make/extension.mk

include scripts/make/ios.mk
include scripts/make/android.mk
include scripts/make/ferroui-browser.mk

# =============================================================================
# Standard Targets
# =============================================================================

## build: C runtime archives + Rust workspace (release) + VSCode and Zed extensions
build: _runtime _runtime_klee $(EXT_NODE_DEPS)
	@echo "==> Building..."
	cargo build --manifest-path src/toolchain/Cargo.toml --release --workspace
	$(MAKE) _zed_build
	cd $(EXT_DIR) && npm run compile

## downstream: The main branches of the split repositories in target/downstream: Nimblesite/osprey-packages
##             with its released toolchain, Nimblesite/perception with its locked packages, Osprey Native
##             laid over this checkout (gitignored paths), for the tests that read them. Expect "downstream: <name> at main <commit>" for each. [REPO-SPLIT-CANARY]
.PHONY: downstream canaries
downstream:
	bash scripts/ci/downstream.sh

## canaries: Two smoke journeys of each split repository's app against this compiler: Osprey Native's
##           casting player, Perception Studio and the package manager's CLI. Expect two
##           "# tests=1 passed=1" lines per app; each app's full suite runs in its own CI. [REPO-SPLIT-CANARY]
##           CI only (downstream refuses to lay files over a local checkout): Linux test-canary, macOS
##           test-apple Canaries, Windows windows-canaries.
canaries: build downstream
	$(MAKE) _canaries

## vsix-headless: The whole VS Code suite, the installed VSIX included, in a Linux container on a virtual screen: no window
##      opens here. Needs a running Docker. It tests HEAD with the changes to tracked files. OSPREY_TEST_GREP=<regex>
##      narrows the first suite. Expect "passing" twice and no "failing". `make test` and `make preflight` use it on a Mac.
.PHONY: vsix-headless
vsix-headless:
	$(MAKE) _vsix_headless

## split-canaries: The split repositories' own suites, from each one's main, under GC and ARC against this
##                 compiler: every osprey-ai package and port but Qwen, flosprey's golden suites, every
##                 osprey-examples check (the AST map against this checkout's ast.td) and the package manager's
##                 client, registry server and suites. CANARY="flosprey" narrows
##                 it; CI's test-split-canaries runs each on its own runner, and osprey-native's host-free suites
##                 there only, because they are laid over the checkout. A canary tripped in
##                 scripts/ci/canary-breaker.txt prints "BREAKER" instead. Expect "CANARY <name>: <n> checks,
##                 0 failed" for each; one that matches no checks fails. [REPO-SPLIT-CANARY-FLUTTER-AI]
##                 [EXAMPLES-CANARY] [REPO-SPLIT-CANARY-NATIVE] [REPO-SPLIT-CANARY-PACKAGES]
##                 [REPO-SPLIT-CANARY-FLOOR]
.PHONY: split-canaries
split-canaries:
	bash scripts/ci/split-canaries.sh target/release/osprey $(CANARY)

_canaries:
	$(MAKE) -j3 -k -C src/toolchain/targets/tests casting perception packages OSPREY_PREBUILT=1

## example-canaries: The in-repo app canary [EXAMPLES-CANARY-IN-REPO]: the Clean Architecture todo app builds with
##                   warnings as errors and its whole suite passes under GC and ARC, on this checkout's @osprey/json.
##                   Expect "# tests=<n> passed=<n> failed=0 skipped=0" twice. The handlers examples run in the
##                   effects_suite Rust tests. CI runs it in test-canary.
.PHONY: example-canaries
example-canaries: build
	$(MAKE) _example_canaries

_example_canaries:
	bash scripts/ci/example-canaries.sh $(BIN)

## publish-packages: Sign registry release intents for PACKAGES="graphics json" (directories under
##   src/osprey/packages) from main through .github/workflows/publish-packages.yml. Expect one
##   "Publish @osprey/<name>" job per package ending in "status: 0"; each release then waits for two
##   of three @osprey reviewers. Needs each package bound and granted. [PACKAGE-HOSTED-PUBLISH-CI]
.PHONY: publish-packages
publish-packages:
	@test -n "$(PACKAGES)" || { echo 'usage: make publish-packages PACKAGES="graphics json"'; exit 2; }
	gh workflow run publish-packages.yml --ref main -f packages="$(PACKAGES)"

## audit: Full dependency vulnerability scan; scanner errors and advisories fail.
.PHONY: audit
audit:
	osv-scanner scan source --recursive --all-vulns --config=src/toolchain/osv-scanner.toml .

## test: Fail-fast tests + coverage + per-project threshold enforcement.
##       Projects listed in coverage-thresholds.json are each tested + checked.
test: build _build_c_runtime_tests
	@echo "==> Testing (fail-fast + coverage + per-project thresholds)..."
	$(MAKE) _test_runtime_incremental
	$(MAKE) _test_rust
	$(MAKE) _coverage_check_rust
	$(MAKE) _check_programs
	$(MAKE) _test_packages
	$(MAKE) _coverage_check_packages
	$(MAKE) _test_c_runtime
	$(MAKE) _test_hunt_mock
# The KLEE engine gates (_test_hunt, _test_hunt_crashes, _test_hunt_clean) are
# deliberately NOT here, as in CI: they cannot go green while issues #306 and
# #307 are open. Run them by hand on a machine with KLEE. [SYMEX-CRASH-GATE]
	$(MAKE) _coverage_check_c_runtime
# _test_language_corpus is deliberately NOT here. It runs every program in
# src/osprey/tests/ through the TAP subcommand, and _test_goldens then runs every one of
# them AGAIN — `run_test_corpus.sh` checks the in-language assertions AND the
# byte-exact golden in a single pass (see its header), so the golden run is
# strictly the stronger of the two observations. Executing the same assertions
# twice buys nothing and doubles the slowest stage in the build. The `osprey
# test` subcommand itself stays covered by the CLI e2e suite and the osprey-examples canary.
	$(MAKE) _conformance-gc
	$(MAKE) _conformance-arc
	$(MAKE) _doctests-gc
	$(MAKE) _doctests-arc
	$(MAKE) _conformance-ownership
	$(MAKE) _test_proof_kernel
	$(MAKE) _test_math_oracle
	$(MAKE) _check_error_model_probes
	$(MAKE) _test_disciplines
	$(MAKE) _test_profiler
	$(MAKE) _vsix_bundle
	$(MAKE) _test_vscode_extension
	$(MAKE) _test_zed_stdio
	$(MAKE) _coverage_check_vscode_extension
	$(MAKE) _test_bench_tools


## lint: Run all linters/analyzers (read-only). Checks formatting but does
## NOT rewrite it — `make fmt` does that. The fmt check lives HERE because
## `lint` is what the required CI job runs; a format gate only in an optional
## job cannot block a merge.
lint: _deslop _lint

## typescript-conformance: TypeScript parser conformance. Runs the pinned
##   oxc_parser, the published tsrs_parser and the pinned tsc 7 over
##   TypeScript's parser and compiler conformance corpus (fetched into
##   target/ts-conformance at the commit tsc 7.0.2 pins), prints the agreement
##   table and fails if the TypeScript-flavor frontend panics on any file.
.PHONY: typescript-conformance
typescript-conformance:
	cargo build --manifest-path src/toolchain/Cargo.toml --release -p osprey-syntax --example ts_conformance
	cd scripts/typescript && npm ci --no-audit --no-fund
	node scripts/typescript/conformance.mjs

## typescript-lint: OPTIONAL. Check that every TypeScript-flavor source is
##   also valid TypeScript under the pinned tsc (scripts/typescript). The
##   compiler never needs it. Expected: "N TypeScript-flavor sources linted by
##   tsc Version 7.0.2, 0 failed".
typescript-lint: build
	cd scripts/typescript && npm ci --no-audit --no-fund && node lint.mjs

## models: Regenerate the Rust models from their typeDiagram schemas with the built compiler: the
##   AST (src/toolchain/schemas/ast.td), its JSON encoder [VERIFY-EMBEDDING-AST], the target row
##   (src/toolchain/schemas/target.td) and the checker protocol (src/toolchain/schemas/discipline.td). Expect
##   no output; `make _check_programs` fails when a committed model differs from the generated one.
##   [TARGET-STAGES-MODELS] [TARGET-MODEL]
models:
	$(call RUST_MODEL,src/toolchain/schemas/ast.td) > $(AST_MODEL).tmp && mv $(AST_MODEL).tmp $(AST_MODEL)
	$(call RUST_MODEL,src/toolchain/schemas/target.td) > $(TARGET_MODEL).tmp && mv $(TARGET_MODEL).tmp $(TARGET_MODEL)
	$(call RUST_MODEL_JSON,src/toolchain/schemas/ast.td) > $(AST_MODEL_JSON).tmp && mv $(AST_MODEL_JSON).tmp $(AST_MODEL_JSON)
	$(call RUST_MODEL,src/toolchain/schemas/discipline.td) > $(DISCIPLINE_MODEL).tmp && mv $(DISCIPLINE_MODEL).tmp $(DISCIPLINE_MODEL)

## fmt: Format all code in-place. Pass CHECK=1 for read-only check (CI use).
fmt: $(EXT_NODE_DEPS)
	@echo "==> Formatting$(if $(CHECK), (check mode),)..."
	cargo fmt --manifest-path src/toolchain/Cargo.toml --all$(if $(CHECK), --check,)
	cd $(EXT_DIR) && npx prettier$(if $(CHECK), --check, --write) .

## media: Copy the published videos, posters and captions from the Videos checkout (../Videos, or VIDEOS_DIR=<path>) into their paths here, then commit them; prints "media: copied N files".
.PHONY: media ferroui-browser
media:
	@scripts/media/copy.sh

## ferroui-browser: [FERROUI-WASM] FerroUI's C library as a browser module that exports every function of
##                  ferroui.h, for src/osprey/examples/wasm/ferroui-host.mjs, built from FerroUI's source at
##                  scripts/ferroui-capi-version with FerroUI's own browser tools (Emscripten, wasm-bindgen), all kept
##                  in FERROUI_BROWSER_HOME. Writes src/osprey/examples/wasm/build/ferroui/ and the ABI table beside it.
ferroui-browser: _ferroui-browser

## website: Build the website's pages and serve it at http://localhost:8080 replacing one already running (WEBSITE_PORT=<n> to change; Ctrl-C stops it).
##          Compiles the playground's files only when one is missing; refresh them with `make -C src/toolchain/website wasm-site`.
WEBSITE_PORT ?= 8080
WEBSITE_WASM = $(addprefix src/osprey/examples/wasm/build/,osprey-browser.wasm osprey_runtime_wasm_arc.wasm ferroui/ferroui-loader.js \
  ferroui-abi.json ferroui-counter.json flutter-counter.json orrery.json studio.osp.wasm studio.ospml.wasm)
.PHONY: website
website: media $(WEBSITE_NODE_DEPS)
	@pkill -f 'tests/serve[.]cjs $(WEBSITE_PORT)$$' || true
	@for file in $(WEBSITE_WASM); do test -s $$file || { echo "==> $$file is missing: building the playground"; exec $(MAKE) -C src/toolchain/website wasm-site; }; done
	cd src/toolchain/website && npm run build && node tests/serve.cjs $(WEBSITE_PORT)

## clean: Remove all build artifacts
clean:
	@echo "==> Cleaning..."
	cargo clean --manifest-path src/toolchain/Cargo.toml
	$(RM) $(RTB) src/toolchain/compiler/lib
	cd $(EXT_DIR) && $(RM) out dist coverage test.log

# The commit make ci started on: a commit landing mid-run is not stamped as tested.
override CI_HEAD := $(shell git rev-parse HEAD)

# A green stamp belongs to the starting commit in a clean checkout.
define check_ci_source
	@head=$$(git rev-parse --verify HEAD) && test "$$head" = "$(CI_HEAD)" && \
		changes=$$(git status --porcelain --untracked-files=normal) && test -z "$$changes" || { \
		echo 'CI approval requires a clean checkout of the starting commit' >&2; exit 1; }
endef

## ci: dependency audit + lint + test + build + hawk + the docs suite (full CI simulation)
ci: _invalidate_ci_stamp
	$(MAKE) audit
	$(MAKE) _ci-contracts
	$(MAKE) lint
	$(MAKE) test
	$(MAKE) -C src/toolchain hawk
	$(MAKE) -C src/toolchain/website docs-html-test
	$(check_ci_source)
	mkdir -p target && echo $(CI_HEAD) > target/ci-green

# External advisories can turn the same commit red on a later run.
.PHONY: _invalidate_ci_stamp
_invalidate_ci_stamp:
	$(RM) target/ci-green
	$(check_ci_source)

.PHONY: _ci-contracts
_ci-contracts:
	bash scripts/proof/proof-guard.sh
	bash scripts/proof/ir-import.test.sh
	node --test scripts/ci/root-layout.test.mjs scripts/ci/spec-links.test.mjs
	node scripts/ci/root-layout.mjs
	node scripts/ci/spec-links.mjs
	$(MAKE) _repo-rules
	node --test scripts/ci/apt-prefetch.test.mjs scripts/ci/fetch.test.mjs scripts/ci/ci-scope.test.mjs scripts/ci/preflight.test.mjs scripts/ci/verify-threshold-ratchet.test.mjs scripts/ci/proof-spawn.test.mjs scripts/ci/workflow-supply-chain.test.mjs scripts/ci/vsix-bundle-replace.test.mjs scripts/ci/test-editor-parity.test.mjs scripts/ci/release-smoke.test.mjs scripts/ci/publish-vsix.test.mjs scripts/ci/package-source.test.mjs scripts/ci/package-live.test.mjs scripts/ci/main-artifact.test.mjs scripts/ci/devcontainer.test.mjs

# [CI-REPO-RULES] The rules that the files, the workflows and the commits themselves show. The last release of Osprey runs
# them, so a compiler that this change breaks can't hide a violation. The planted violations come first.
# A compiler links the runtime of the checkout it runs in, so a built runtime needs the compiler that was built with it.
RULES_OSPREY ?= $(if $(and $(wildcard $(BIN)),$(wildcard src/toolchain/compiler/bin/libfiber_runtime_gc.a)),$(abspath $(BIN)),$(firstword $(shell command -v osprey-release || command -v osprey) $(abspath $(BIN))))
_repo-rules: export PATH := $(GNU_PATH_PREFIX)$(PATH)
.PHONY: _repo-rules _code-rules _code_rules_tool _rules-base
_repo-rules: _rules-base
	OSPREY_BIN="$(RULES_OSPREY)" "$(RULES_OSPREY)" scripts/ci/repo-rules-test.py --run --quiet | tee target/repo-rules-test.log | tail -n 60; tail -1 target/repo-rules-test.log | grep -q ', 0 failed$$'
	RULE=test "$(RULES_OSPREY)" scripts/ci/release-signed.py --run --quiet | tee target/release-signed.log; tail -1 target/release-signed.log | grep -q ', 0 failed$$'
	RULE=test "$(RULES_OSPREY)" scripts/ci/tag-release.py --run --quiet | tee target/tag-release.log; tail -1 target/tag-release.log | grep -q ', 0 failed$$'
	"$(RULES_OSPREY)" scripts/ci/repo-rules.py --run --quiet | tee target/repo-rules.log | tail -n 200; tail -1 target/repo-rules.log | grep -q ', 0 failed$$'

# _code-rules: the rules that only a parser can hold: skipped, hollow and deleted tests, code that judges source by its
# text, functions of 20 lines or more. Fails on what is new or worse than on the base [CI-CODE-RULES].
_code-rules: _rules-base _code_rules_tool
	mkdir -p target/code-rules && git ls-files > target/code-rules/files
	base=target/rules-base/$$(cat target/rules-base/commit) && git diff -M --diff-filter=R --name-status $$(cat target/rules-base/commit) HEAD > target/code-rules/moved && target/release/code-rules $$base $$base.files . target/code-rules/files target/code-rules/moved

_code_rules_tool:
	$(if $(OSPREY_PREBUILT),test -x target/release/code-rules,cargo build --manifest-path src/toolchain/Cargo.toml --release -p osprey-code-rules)

# _rules-base: lays the tree that old debt is measured against in target/rules-base, in a folder named after its commit
# [CI-RULE-DEBT]: where this branch left main, so nothing that the branch itself brought counts as old.
_rules-base:
	mkdir -p target/rules-base
	git merge-base origin/main HEAD > target/rules-base/commit
	base=$$(cat target/rules-base/commit) && mkdir -p target/rules-base/$$base && GIT_LFS_SKIP_SMUDGE=1 git archive $$base | tar -x -C target/rules-base/$$base && git ls-tree -r --name-only $$base > target/rules-base/$$base.files

_runtime_wasm _runtime_wasm_direct _test_wasm_goldens _test_wasm_doctests: export PATH := $(WASM_PATH_PREFIX)$(PATH)

## before-push: The quick checks that catch most red pushes, on your commits since the pushed branch: Rust formatting, planted breaks, proof guard, coverage thresholds, every changed Osprey program with warnings as errors, the programs that must fail, the twins in other flavors, and every changed test against its golden under GC and ARC. Needs `make build`. Expect "before-push: 0 failed"; anything else is not pushed.
.PHONY: before-push
before-push:
	bash scripts/ci/before-push.sh

## preflight: Every check the PR workflows run (each run: step and the emulator script, read from ci.yml and the workflows it calls), each run even after one fails, coverage gates last; prints a PASS/FAIL/SKIP table (also target/preflight/summary.md) and fails if any check failed. ONLY=<regex> runs a subset.
.PHONY: preflight
preflight:
	node scripts/ci/preflight.mjs $(if $(ONLY),--only='$(ONLY)')

## setup: Install the development tools a fresh clone lacks (the dev container image already has them)
setup: $(EXT_NODE_DEPS) $(WEBSITE_NODE_DEPS)
	@echo "==> Setting up development environment..."
	rustup component add rustfmt clippy llvm-tools-preview
	command -v cargo-llvm-cov >/dev/null 2>&1 || cargo install cargo-llvm-cov
	bash scripts/ci/install-deslop.sh
	node scripts/ci/link-skills.mjs
	@echo "==> Setup complete. Run 'make ci' to validate."

## loc: Count lines of code per project with a pinned cloc into docs/contributing/lines-of-code.md (REF=<commit>, default HEAD). Expect "<report>: <n> lines of code at <commit>".
.PHONY: loc
loc:
	node scripts/make/loc.mjs $(REF)

## paper: Build the PDF of a paper from its LaTeX source with pdflatex and bibtex (PAPER=<folder>, default docs/papers/overfitting). The PDF is build output and is never committed. Expect "paper: target/papers/<name>/paper.pdf written, 0 failed".
.PHONY: paper
paper: build
	@set -o pipefail && $(BIN) scripts/papers/build-pdf.py --run --quiet --no-warnings -- $(or $(PAPER),docs/papers/overfitting) | awk '{print; last = $$0} END {exit last !~ / 0 failed$$/}'

## help: List every public target with its usage and expected result.
.PHONY: help
help:
	@grep -hE '^##' $(MAKEFILE_LIST) | sed 's/^## \{0,1\}//'
	@for folder in $(MAKE_FOLDERS); do echo; echo "make -C $$folder <target>:"; grep -hE '^##' $$folder/Makefile | sed 's/^## \{0,1\}/  /'; done

## run: Compile and run an Osprey file (usage: make run FILE=<path>)
run: build
	@if [ -z "$(FILE)" ]; then echo "Usage: make run FILE=<path>"; exit 1; fi
	./$(BIN) $(FILE) --run

## install: Install osprey + runtime archives system-wide
install: build
	cargo install --path src/toolchain/crates/osprey-cli --force
	sudo $(MKDIR) /usr/local/lib
	sudo cp $(RTB)/libfiber_runtime*.a $(RTB)/libhttp_runtime*.a /usr/local/lib/
	@echo "==> installed osprey and runtime archives."
