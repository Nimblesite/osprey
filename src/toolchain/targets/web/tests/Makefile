# Each web app's tests in a real browser. One target runs one app. Recipes run from the repo root
# through scripts/make/forward.mk. Tests with no host at all: src/toolchain/targets/tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: cms

## cms: Browser end-to-end journeys for the Git CMS (src/osprey/examples/cms): real Chromium drives
##      the Osprey Native editor (tree, selection, syntax colours, blocks, ribbon, save, publish, upload,
##      delete) and an author's post from the editor to the built Eleventy site.
cms: export PATH := $(WASM_PATH_PREFIX)$(PATH)
cms: build _runtime_wasm $(CMS_E2E_NODE_DEPS)
	cd src/osprey/examples/cms/tests && npx playwright install chromium && OSPREY="$(CURDIR)/$(BIN)" npx playwright test
endif
