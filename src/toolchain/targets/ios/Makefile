# The iPhone apps. Recipes run from the repo root through scripts/make/forward.mk; `make help` at the
# root lists these too. Each app's tests: src/toolchain/targets/ios/tests, and with no host at all, src/toolchain/targets/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: examples

## examples: Build the iPhone and simulator libraries and SwiftUI example apps.
##           Requires macOS, Xcode and both iOS SDKs. Device output is unsigned.
examples: _ios-examples
endif
