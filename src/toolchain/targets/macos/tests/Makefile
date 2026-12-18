# Each macOS app's tests on its real host [UI-MACHINE-SELF-TEST]. One target runs one app: <app> in a
# real window, <app>-headless with the same script and no window to see. Records go to target/.
# Tests with no host at all, the same on every platform: tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile
.PHONY: examples graphics tally tally-headless

## tally-headless: Tally as a C library under its reference host, which seals each frame and reads
##                 every control in place from shared memory. [NATIVE-SHM-VIEW]
tally-headless:
	$(MAKE) -C $(ROOT) _tally-reference

## tally: Tally on the SwiftUI view host with no window: the host leases each frame, reads the
##        controls in place and checks every text, colour and size it would draw. [NATIVE-SHM-VIEW]
tally:
	$(MAKE) -C $(ROOT) _tally-swift VIEW_ARGS=--view-check

## examples: The iPhone C ABI fixture and the whole corpus against the same goldens and skip manifest,
##           on this Mac.
examples: _macos-examples _runtime
	$(MAKE) _test_macos

## graphics: Render every graphics scene for GFX_SMOKE_FRAMES frames and require each to report them.
##           Needs a desktop session and a Metal GPU.
graphics:
	$(MAKE) _graphics-smoke

endif
