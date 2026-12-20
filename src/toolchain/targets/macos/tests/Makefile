# Each macOS app's tests on its real host [UI-MACHINE-SELF-TEST]. One target runs one app: <app> in a
# real window, <app>-headless with the same script and no window to see. Records go to target/.
# Tests with no host at all, the same on every platform: tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile
.PHONY: examples graphics

## examples: The iPhone C ABI fixture and the whole corpus against the same goldens and skip manifest,
##           on this Mac.
examples: _macos-examples _runtime
	$(MAKE) _test_macos

## graphics: Render every graphics scene for GFX_SMOKE_FRAMES frames and require each to report them.
##           Needs a desktop session and a Metal GPU.
graphics:
	$(MAKE) _graphics-smoke

endif
