# FerroUI's C library in a web page [FERROUI-WASM], included by the Makefile.
.PHONY: _ferroui-browser _ferroui-browser-source
FERROUI_BROWSER_HOME ?= $(HOME)/.cache/osprey/ferroui-browser
FERROUI_BROWSER_SRC ?= $(FERROUI_BROWSER_HOME)/src
FERROUI_BROWSER_TOOLS ?= $(FERROUI_BROWSER_HOME)/tools
FERROUI_BROWSER_CRATE ?= $(FERROUI_BROWSER_HOME)/crate
FERROUI_BROWSER_HERE := $(CURDIR)/src/toolchain/ferroui-browser
FERROUI_BROWSER_OUT := src/osprey/examples/wasm/build
FERROUI_BROWSER_PIN = $(shell tr -d '[:space:]' < scripts/ferroui-capi-version)

_ferroui-browser-source:
	mkdir -p $(FERROUI_BROWSER_SRC) $(FERROUI_BROWSER_CRATE)/wwwroot
	git -C $(FERROUI_BROWSER_SRC) rev-parse --git-dir >/dev/null 2>&1 || git init --quiet $(FERROUI_BROWSER_SRC)
	git -C $(FERROUI_BROWSER_SRC) cat-file -e $(FERROUI_BROWSER_PIN) 2>/dev/null || git -C $(FERROUI_BROWSER_SRC) fetch --quiet --depth 1 https://github.com/wieslawsoltes/FerroUI.git $(FERROUI_BROWSER_PIN)
	git -C $(FERROUI_BROWSER_SRC) -c advice.detachedHead=false checkout --quiet --force $(FERROUI_BROWSER_PIN)
	git -C $(FERROUI_BROWSER_SRC) submodule update --quiet --init --depth 1 third_party/ProGPU
	# Only as a Rust dependency: Skia for the browser cannot be linked into the shared library the crate also names.
	perl -pi -e 's/^crate-type = .*/crate-type = ["rlib"]/' $(FERROUI_BROWSER_SRC)/src/FerroUI.CApi/Cargo.toml
	# FerroUI pins a D-Bus library with a known flaw (RUSTSEC-2026-0724, RUSTSEC-2026-0740, RUSTSEC-2026-0752). No web page is built with it, but the lock names it.
	perl -pi -e 's/^(zbus = \{ version = ")=6\.5\.0"/$${1}=6.12.0"/' $(FERROUI_BROWSER_SRC)/Cargo.toml
	grep -q '^zbus = { version = "=6.12.0"' $(FERROUI_BROWSER_SRC)/Cargo.toml

_ferroui-browser: _ferroui-browser-source
	test -f $(FERROUI_BROWSER_TOOLS)/env.sh || bash $(FERROUI_BROWSER_SRC)/scripts/browser/setup.sh $(FERROUI_BROWSER_TOOLS)
	sed -e "s|@HERE@|$(FERROUI_BROWSER_HERE)|g" -e "s|@FERROUI@|$(FERROUI_BROWSER_SRC)|g" $(FERROUI_BROWSER_HERE)/Cargo.toml.in > $(FERROUI_BROWSER_CRATE)/Cargo.toml
	printf '%s\n' '<!doctype html><html><head><title>FerroUI</title>' '</head><body></body></html>' > $(FERROUI_BROWSER_CRATE)/wwwroot/index.html
	cp $(FERROUI_BROWSER_HERE)/Cargo.lock $(FERROUI_BROWSER_CRATE)/Cargo.lock
	mkdir -p $(FERROUI_BROWSER_OUT)
	node scripts/wasm/ferroui-abi.mjs src/osprey/packages/ferroui/src/abi.osp $(FERROUI_BROWSER_OUT)/ferroui-abi.json $(FERROUI_BROWSER_CRATE)/exports.rs
	FERROUI_OSPREY_EXPORTS=$(FERROUI_BROWSER_CRATE)/exports.rs FERROUI_BROWSER_WORKSPACE=$(FERROUI_BROWSER_CRATE) \
	    bash -c '. $(FERROUI_BROWSER_TOOLS)/env.sh && bash $(FERROUI_BROWSER_SRC)/scripts/build-browser.sh ferroui-osprey-browser --reuse-webapp'
	# Skia has the linker leave a function it cannot find to the page, where calling it ends the application: none may be FerroUI's.
	! grep -o 'missing function: ferro_[a-z0-9_]*' $${CARGO_TARGET_DIR:-$(FERROUI_BROWSER_CRATE)/target}/browser/ferroui-osprey-browser/ferroui-osprey-browser.js
	rm -rf $(FERROUI_BROWSER_OUT)/ferroui && mkdir -p $(FERROUI_BROWSER_OUT)
	cp -R $${CARGO_TARGET_DIR:-$(FERROUI_BROWSER_CRATE)/target}/browser/ferroui-osprey-browser $(FERROUI_BROWSER_OUT)/ferroui
	cp $(FERROUI_BROWSER_SRC)/LICENSE $(FERROUI_BROWSER_SRC)/NOTICE.md $(FERROUI_BROWSER_OUT)/ferroui/
	cp $(FERROUI_BROWSER_SRC)/src/FerroUI.Fonts.Inter/LICENSE $(FERROUI_BROWSER_OUT)/ferroui/Inter-LICENSE.txt
