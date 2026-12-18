# The desktop apps on macOS. Recipes run from the repo root through scripts/make/forward.mk;
# `make help` at the root lists these too. Windows: windows.
# Each app's tests: src/toolchain/targets/macos/tests, and with no host at all, src/toolchain/targets/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: examples graphics

## examples: Build the Mac runtime, the compiler and the three graphics scenes, each a Swift host linked to the Mac slice. Requires an Apple silicon
##           Mac with Xcode. [IOS-TARGET-MACOS]
examples: _macos-examples

## graphics: Build the Metal graphics host and run the animated GPU demo. Osprey drives the scene; the
##           GPU shades every pixel through Metal in a Swift host linked to the Mac slice, and the Osprey
##           sources are the same files Windows draws through Direct3D 12. SCENE=kali|opal|character picks
##           the scene; GFX_WARN overrides the C warning set. See https://github.com/Nimblesite/osprey-examples/blob/main/src/osprey/examples/graphics/README.md.
graphics:
	$(MAKE) _graphics

endif
