# Each Android app's tests on the selected emulator or device. One target runs one app. Recipes run
# from the repo root through scripts/make/forward.mk. Tests with no host at all: src/toolchain/targets/tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: goldens flutter-impeller

## flutter-impeller: Render an Osprey Material divider on an arm64 Android device and compare every pixel.
flutter-impeller: _runtime_android_arm64_arc
	OSPREY_BIN="$(CURDIR)/$(BIN)" bash scripts/mobile/test-flutter-impeller.sh

## goldens: The test corpus on the selected Android device against the native goldens, then the C ABI
##          tools check. The goldens need the runtime archives, so they are ordered by a recipe line
##          rather than listed as a sibling prerequisite: under `make -j` siblings may run at once, and
##          the corpus would race the archive it links.
goldens: _runtime_android
	$(COMPILER_BUILD)
	$(MAKE) _test_android_goldens
	OSPREY_BIN="$(CURDIR)/$(BIN)" bash scripts/mobile/test-android.sh
endif
