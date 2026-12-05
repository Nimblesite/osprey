# Each macOS app's tests on its real host [UI-MACHINE-SELF-TEST]. One target runs one app: <app> in a
# real window, <app>-headless with the same script and no window to see. Records go to target/.
# Tests with no host at all, the same on every platform: tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile
.PHONY: examples graphics qwen qwen-headless tally tally-headless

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

## qwen: The Qwen server on the real weights and Metal: generate, chat with tools, the OpenAI route,
##       checkpoint reuse and the num_ctx limit, through the real ollama and openai clients; the GGUF is
##       pulled first if it is missing. Unload Ollama's resident model first.
qwen: _runtime
	$(COMPILER_BUILD)
	$(MAKE) -C $(ROOT) _qwen-lanes LANES=real

## qwen-headless: The Qwen model suite on the Metal device, equal to the golden byte for byte, with at
##                least one Metal dispatch completed (the local coding model plan Phase 3).
qwen-headless: _runtime
	$(COMPILER_BUILD)
	$(MAKE) -C $(ROOT) _qwen-suite MEMORY=arc QWEN_GPU=metal
endif
