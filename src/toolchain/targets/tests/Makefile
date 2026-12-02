# Each app's headless tests: no host, no window and no network, so they run the same on every
# platform. One target runs one app. Tests on a real host: src/toolchain/targets/macos/tests, src/toolchain/targets/windows/tests, src/toolchain/targets/ios/tests, src/toolchain/targets/android/tests and src/toolchain/targets/web/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: bank casting cleanarch cms python-app-ports qwen qwen-pull-headless signal-flow workbench workbench-proof-assets

## bank: Talon Bank's pure domain layer.
bank: build
	$(MAKE) _bank_test

## casting: Two smoke journeys of Osprey Native's casting player (laid by `make downstream`), host-free:
##          a whole cast and the skins; each must run exactly one passing test. Native's CI runs the
##          player's full suite. [REPO-SPLIT-CANARY]
CASTING_SMOKE := "a whole cast: find TVs, open a file, play, pause, seek, change volume and speed, stop and replay" \
	"skins change the palette, never the controls"
casting: _runtime
	$(COMPILER_BUILD)
	for journey in $(CASTING_SMOKE); do \
	  $(BIN) test src/osprey/examples/casting/test --filter "$$journey" > target/casting-smoke.txt || { cat target/casting-smoke.txt; exit 1; }; \
	  cat target/casting-smoke.txt; grep -q '^# tests=1 passed=1 failed=0' target/casting-smoke.txt || { echo "FAIL: casting smoke ran no '$$journey'"; exit 1; }; \
	done

## cms: The Git CMS server's HTTP API under GC and ARC over a throwaway site: edit, save, publish,
##      upload in parts and every unsafe path. [CMS-E2E]
cms: export PATH := $(WASM_PATH_PREFIX)$(PATH)
cms: build _runtime_wasm
	OSPREY="$(CURDIR)/$(BIN)" node src/osprey/examples/cms/tests/e2e.mjs

## cleanarch: The Clean Architecture todo port's use cases under GC and ARC. [EXAMPLE-CLEANARCH-INV-TESTS]
cleanarch: _runtime
	$(COMPILER_BUILD)
	$(MAKE) _test_cleanarch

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
