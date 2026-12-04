# The web apps: Osprey compiled to WebAssembly and served to the browser. Recipes run from the repo root
# through scripts/make/forward.mk; `make help` at the root lists these too. Their tests: src/toolchain/targets/web/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: cms

## cms: Build and run the Git CMS (src/osprey/examples/cms) on fresh throwaway sites, each with a bare
##      "published" remote: the fixture at http://127.0.0.1:4397 and a copy of the Eleventy sample
##      site at http://127.0.0.1:4398 (Ctrl-C to stop).
cms: export PATH := $(WASM_PATH_PREFIX)$(PATH)
cms: build _runtime_wasm $(CMS_E2E_NODE_DEPS)
	@(sleep 20; command -v open >/dev/null && open http://127.0.0.1:4397) &
	OSPREY="$(CURDIR)/$(BIN)" node src/osprey/examples/cms/tests/serve.mjs
endif
