# Each app's headless tests: no host, no window and no network, so they run the same on every
# platform. One target runs one app. Tests on a real host: src/toolchain/targets/macos/tests, src/toolchain/targets/windows/tests, src/toolchain/targets/ios/tests, src/toolchain/targets/android/tests and src/toolchain/targets/web/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: bank casting cleanarch cms packages perception python-app-ports qwen qwen-pull-headless signal-flow workbench workbench-proof-assets

## bank: Talon Bank's pure domain layer.
bank: build
	$(MAKE) _bank_test

## casting: Two smoke journeys of Osprey Native's casting player (laid by `make downstream`), host-free:
##          a whole cast and the skins. Its full suite runs in Native's CI. [REPO-SPLIT-CANARY]
casting: _runtime
	$(COMPILER_BUILD)
	bash scripts/ci/app-smoke.sh $(BIN) . src/osprey/examples/casting/test default \
	  "a whole cast: find TVs, open a file, play, pause, seek, change volume and speed, stop and replay" \
	  "skins change the palette, never the controls"

## cms: The Git CMS server's HTTP API under GC and ARC over a throwaway site: edit, save, publish,
##      upload in parts and every unsafe path. [CMS-E2E]
cms: export PATH := $(WASM_PATH_PREFIX)$(PATH)
cms: build _runtime_wasm
	OSPREY="$(CURDIR)/$(BIN)" node src/osprey/examples/cms/tests/e2e.mjs

## cleanarch: The Clean Architecture todo port's use cases under GC and ARC. [EXAMPLE-CLEANARCH-INV-TESTS]
cleanarch: _runtime
	$(COMPILER_BUILD)
	$(MAKE) _test_cleanarch

## packages: Two smoke journeys of the package manager's CLI (Nimblesite/osprey-packages, laid by `make
##           downstream`) under GC: doctor on a healthy host and verified installed bytes. Its full suite
##           runs in its own CI. [REPO-SPLIT-CANARY]
packages: _runtime
	$(COMPILER_BUILD)
	OSPREY_E2E_COMPILER="$(abspath $(BIN))" OSPREY_E2E_MEMORY=gc bash scripts/ci/app-smoke.sh $(BIN) target/downstream/osprey-packages \
	  src/manager/cli/tests gc "dispatch: doctor on a healthy host" "fetch: installed bytes are verified"

## perception: Two smoke journeys of Perception Studio (Nimblesite/perception, laid by `make downstream`):
##             every example song opens, and the note cache's SHA-256 address. Its full suite runs in
##             its own CI. [REPO-SPLIT-CANARY]
perception: _runtime
	$(COMPILER_BUILD)
	bash scripts/ci/app-smoke.sh $(BIN) . src/studio/test default \
	  "every example song opens with playable tracks" "the note cache's content address is the FIPS 180-4 SHA-256 of the key"

## python-app-ports: Verify the classifier, vector search and text evaluation ports.
python-app-ports: build
	$(MAKE) _test_python_app_ports

## qwen: The Qwen model suite on the host under GC and ARC, each equal to the golden byte for byte, and
##       the server's fixture-table lanes through the real ollama and openai clients
##       (~/.cache/osprey-llm/oracle-venv). The Metal run: src/toolchain/targets/macos/tests qwen-headless.
qwen: _runtime
	$(COMPILER_BUILD)
	$(MAKE) _qwen-suite MEMORY=gc
	$(MAKE) _qwen-suite MEMORY=arc
	$(MAKE) _qwen-lanes LANES="gc arc"

## qwen-pull-headless: The GGUF pull against a local Range-capable server: fresh, resumed, corrupt, present and missing cases, offline.
qwen-pull-headless:
	sh src/osprey/examples/llms/qwen/pull_test.sh

## signal-flow: The signal-flow editor, driven by accessible label. [UI-MACHINE-TEST]
signal-flow:
	$(MAKE) -C $(ROOT) _app-suite SUITES=src/osprey/packages/signal_flow/tests

## workbench: The Proof Workbench's imported-mathematics cases under GC and ARC.
workbench: build
	for memory in gc arc; do \
	  $(BIN) test src/osprey/workbench/tests --memory=$$memory --filter "proof library file import displays its actual checked statement" || exit 1; \
	  $(BIN) test src/osprey/workbench/tests --memory=$$memory --filter "imported id_imp exposes its actual statement and no assumptions" || exit 1; \
	done

## workbench-proof-assets: Stage and byte-check the 13 bundled proof exports and
##                         2 upstream licences; any extra, missing or changed file fails.
workbench-proof-assets:
	python3 scripts/proof/workbench-proof-assets.py target/workbench-proof-assets
	python3 scripts/proof/workbench-proof-assets.py target/workbench-proof-assets --check
endif
