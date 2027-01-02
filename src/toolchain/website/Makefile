# The website and the WebAssembly builds it publishes. Recipes run from the repo root through scripts/make/forward.mk, with the root's
# configuration and private steps; `make help` at the root lists these too.
# Assignments use `?=`: editor task panels list `NAME :=` lines as targets.
ROOT ?= ../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

## playwright: Build the website assets and run the complete Playwright end-to-end suite.
.PHONY: playwright video-metadata
playwright:
	cd src/toolchain/website && npm test

## video-metadata: Measure delivered MP4 durations for VideoObject and video sitemap metadata (requires ffprobe).
video-metadata:
	cd src/toolchain/website && node scripts/measure-video-metadata.mjs

wasm wasm-site wasm-browser-compiler: export PATH := $(WASM_PATH_PREFIX)$(PATH)

.PHONY: wasm wasm-site wasm-browser-compiler wasm-flosprey-counter wasm-serve docs docs-html-test

## docs: Rebuild the compiler and regenerate built-in reference pages and ML twins.
##       Removed builtins are pruned; generated pages remain untracked.
docs:
	cd $(ROOT) && cargo build --manifest-path src/toolchain/Cargo.toml -p osprey-cli
	cd src/toolchain/website && OSPREY_BIN="$(abspath $(ROOT))/target/debug/osprey" npm run generate-docs

# Osprey Data Studio in both flavors: compile, validate, and require the same manifest under WASI and the browser shim.
define wasm_studio
$(BIN) src/osprey/examples/wasm/studio.osp   --target=wasm32 --compile -o src/osprey/examples/wasm/build/studio.osp.wasm
$(BIN) src/osprey/examples/wasm/studio.ospml --target=wasm32 --compile -o src/osprey/examples/wasm/build/studio.ospml.wasm
$(call wasm_validate,src/osprey/examples/wasm/build/studio.osp.wasm src/osprey/examples/wasm/build/studio.ospml.wasm)
node scripts/wasm/wasm-smoke.mjs         src/osprey/examples/wasm/build/studio.osp.wasm   src/osprey/examples/wasm/studio.expectedoutput
node scripts/wasm/wasm-browser-smoke.mjs src/osprey/examples/wasm/build/studio.osp.wasm   src/osprey/examples/wasm/studio.expectedoutput
node scripts/wasm/wasm-smoke.mjs         src/osprey/examples/wasm/build/studio.ospml.wasm src/osprey/examples/wasm/studio.expectedoutput
node scripts/wasm/wasm-browser-smoke.mjs src/osprey/examples/wasm/build/studio.ospml.wasm src/osprey/examples/wasm/studio.expectedoutput
endef

## wasm: Build everything for the WebAssembly target, ready to go — the wasm
## runtime archive (src/toolchain/compiler/bin/libosprey_runtime_wasm_arc.a), the hello example,
## and Osprey Data Studio in BOTH flavors (studio.{osp,ospml} -> one byte-
## identical manifest that drives the SQLite dashboard in src/osprey/examples/wasm/
## index.html) — then validate them and smoke-run under Node's WASI, the browser
## WASI shim, with committed expected output for hello and both Studio flavors.
## Requires clang (wasm32 backend),
## wasm-ld and a WASI sysroot —
## `brew install lld wasi-libc` (macOS) or the wasi-sdk. See
## docs/specs/compiler/0022-WebAssemblyTarget.md.
wasm: build _runtime_wasm
	@echo "==> compiling the wasm example -> src/osprey/examples/wasm/build/"
	@$(MKDIR) src/osprey/examples/wasm/build
	$(BIN) src/osprey/examples/wasm/hello.osp --target=wasm32 --compile -o src/osprey/examples/wasm/build/hello.wasm
	@echo "==> validating + smoke-running src/osprey/examples/wasm/build/hello.wasm"
	$(call wasm_validate,src/osprey/examples/wasm/build/hello.wasm)
	node scripts/wasm/wasm-smoke.mjs         src/osprey/examples/wasm/build/hello.wasm src/osprey/examples/wasm/hello.expectedoutput
	node scripts/wasm/wasm-browser-smoke.mjs src/osprey/examples/wasm/build/hello.wasm src/osprey/examples/wasm/hello.expectedoutput
	@echo "==> compiling Osprey Data Studio (BOTH flavors) -> src/osprey/examples/wasm/build/"
	$(wasm_studio)
	$(MAKE) _test_wasm_goldens _test_wasm_doctests
	@echo "==> wasm ready: built + validated + WASI/browser smoke green"

# [FERROUI-WASM] FerroUI's browser library beside the playground's other artifacts: kept when it is the one this checkout's
# inputs name, else the one a deploy of main built from the same inputs (seconds), else built here (10 to 12 minutes).
# Its name is the one .github/actions/ferroui-browser gives it with hashFiles: the SHA-256 of the inputs' SHA-256 digests.
FERROUI_LIBRARY ?= src/osprey/examples/wasm/build/ferroui
FERROUI_LIBRARY_INPUTS = scripts/ferroui-capi-version scripts/make/ferroui-browser.mk scripts/wasm/ferroui-abi.mjs \
  src/osprey/packages/ferroui/src/abi_*.osp $$(find src/toolchain/ferroui-browser -type f | sort)
FERROUI_LIBRARY_NAME = ferroui-browser-$$(export LC_ALL=C; for file in $(FERROUI_LIBRARY_INPUTS); do openssl dgst -sha256 -binary "$$file"; done | openssl dgst -sha256 -r | cut -d' ' -f1)
FERROUI_LIBRARY_WHOLE = test -s $(FERROUI_LIBRARY)/ferroui-loader.js -a -s $(FERROUI_LIBRARY)/ferroui_osprey_browser.wasm
.PHONY: _ferroui_library _ferroui_library_name
_ferroui_library_name:
	@echo "$(FERROUI_LIBRARY_NAME)"
_ferroui_library:
	@name="$(FERROUI_LIBRARY_NAME)"; \
	  if $(FERROUI_LIBRARY_WHOLE) && [ "$$(cat $(FERROUI_LIBRARY).name 2>/dev/null)" = "$$name" ]; then exit 0; fi; \
	  echo "==> FerroUI's browser library: $$name"; $(MKDIR) $(FERROUI_LIBRARY) && echo unfinished > $(FERROUI_LIBRARY).name && \
	  if ! GITHUB_REPOSITORY=$${GITHUB_REPOSITORY:-Nimblesite/osprey} scripts/ci/main-artifact.sh "$$name" $(FERROUI_LIBRARY) | grep -x found=true; then \
	    echo "==> no deploy of main has it; building it (10 to 12 minutes)"; make ferroui-browser; fi && \
	  $(FERROUI_LIBRARY_WHOLE) && echo "$$name" > $(FERROUI_LIBRARY).name

## wasm-site: Build only the WebAssembly artifacts published by the website.
##      Used by GitHub Pages before `npm run build`; does not rely on checked-in
##      wasm binaries. Requires clang, wasm-ld, a WASI sysroot, and node.
wasm-site: wasm-browser-compiler _ferroui_library $(if $(OSPREY_PREBUILT),,_runtime_wasm)
ifeq ($(WEBSITE_PREBUILT_COMPILER),1)
	test -x "$(BIN)"
else
	cargo build --manifest-path src/toolchain/Cargo.toml --release -p osprey-cli
endif
	test -s src/toolchain/compiler/bin/$(WASM_ARC_LIB)
	@echo "==> compiling Osprey Data Studio website assets -> src/osprey/examples/wasm/build/"
	@$(MKDIR) src/osprey/examples/wasm/build
	$(wasm_studio)
ifneq ($(FLOSPREY_WEBSITE_ROOT),)
	node scripts/wasm/flosprey-browser-smoke.mjs "$(FLOSPREY_WEBSITE_ROOT)" src/osprey/examples/wasm/build
endif
	@echo "==> website wasm demo ready"

## wasm-browser-compiler: Build and smoke-test in-browser Osprey ML and Dart compilation.
##       Requires the wasm32-wasip1 Rust target and the Wasm C toolchain.
wasm-browser-compiler: _runtime_wasm_direct
	@$(MKDIR) src/osprey/examples/wasm/build
	CC_wasm32_wasip1="$(WASM_CC)" AR_wasm32_wasip1="$(WASM_AR)" CFLAGS_wasm32_wasip1="--sysroot=$(WASI_SYSROOT)" \
	  CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_PROFILE_RELEASE_OPT_LEVEL=3 cargo rustc --locked --release --target wasm32-wasip1 \
	    --manifest-path src/toolchain/Cargo.toml --target-dir target/browser-compiler -p osprey-browser -- -C link-arg=-z -C link-arg=stack-size=8388608
	cp target/browser-compiler/wasm32-wasip1/release/osprey-browser.wasm src/osprey/examples/wasm/build/
	cp src/toolchain/compiler/bin/osprey_runtime_wasm_arc.wasm src/osprey/examples/wasm/build/
	node scripts/wasm/ferroui-abi.mjs src/osprey/packages/ferroui/src src/osprey/examples/wasm/build/ferroui-abi.json
	bash scripts/ci/fetch-flosprey.sh osprey-native
	node scripts/wasm/browser-compiler-smoke.mjs src/osprey/examples/wasm/build

## wasm-flosprey-counter: Compile and exercise the Dart Counter app from the Flosprey checkout.
##       Set FLOSPREY_ROOT to that checkout's path.
FLOSPREY_ROOT ?= $(firstword $(wildcard ../flosprey ../osprey-flutter) ../flosprey)
wasm-flosprey-counter: wasm-browser-compiler
	node scripts/wasm/flosprey-browser-smoke.mjs "$(FLOSPREY_ROOT)" src/osprey/examples/wasm/build

## wasm-serve: Build the wasm target (full `make wasm`), then static-host
##      $(WASM_SERVE_DIR) at http://localhost:$(WASM_SERVE_PORT)/ and open it in
##      your browser. Long-running dev server — Ctrl-C to stop. Override the port
##      with WASM_SERVE_PORT=<n>. (`make wasm` itself stays headless for CI.)
wasm-serve: wasm
	@URL="http://localhost:$(WASM_SERVE_PORT)/"; \
	  command -v python3 >/dev/null 2>&1 || { echo "FAIL: python3 not found (needed for the dev server)"; exit 1; }; \
	  echo "==> serving $(WASM_SERVE_DIR)/ at $$URL — opening browser (Ctrl-C to stop)"; \
	  OPENER=$$(command -v open || command -v xdg-open || true); \
	  if [ -n "$$OPENER" ]; then ( sleep 1; "$$OPENER" "$$URL" >/dev/null 2>&1 || true ) & \
	  else echo "  (no 'open'/'xdg-open' found — browse to $$URL manually)"; fi; \
	  cd $(WASM_SERVE_DIR) && exec python3 -m http.server $(WASM_SERVE_PORT)

## docs-html-test: Browser acceptance for the HTML documentation export. Real
##                 Chromium over file:// — the strictest case, and the one a
##                 reader hits first — covering every theme, custom stylesheet
##                 ordering, user guides, search with no server behind it, the
##                 mobile disclosure and keyboard navigation. Uses the website's
##                 Playwright install.
docs-html-test: build $(WEBSITE_NODE_DEPS)
	@echo "==> Documentation HTML browser acceptance..."
	cd src/toolchain/website && npx playwright install chromium
	node scripts/ci/verify-docs-html.mjs $(BIN)
endif
