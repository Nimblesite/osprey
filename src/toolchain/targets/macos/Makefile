# The macOS examples. Recipes run from the repo root through scripts/make/forward.mk;
# `make help` at the root lists these too.
# Their tests: src/toolchain/targets/macos/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: examples

## examples: Build the Mac runtime, the compiler and osprey-examples' three graphics scenes, each a Swift host linked to the
##           Mac slice. Requires an Apple silicon Mac with Xcode. [IOS-TARGET-MACOS]
examples: _macos-examples

endif
