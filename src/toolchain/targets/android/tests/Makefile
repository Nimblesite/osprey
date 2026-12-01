# Each Android app's tests on the selected emulator or device. One target runs one app. Recipes run
# from the repo root through scripts/make/forward.mk. Tests with no host at all: src/toolchain/targets/tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: bank inbox tally tally-headless flutter-impeller

## bank: Talon Bank on the selected Android device: the host opens it with no person present, requires a
##       first frame and presses its first control. Its rules are tested host-free by `tests bank-app`.
bank:
	$(BANK_ANDROID) bash src/toolchain/hosts/android/run.sh --view-check

## flutter-impeller: Render an Osprey Material divider on an arm64 Android device and compare every pixel.
flutter-impeller: _runtime_android_arm64_arc
	OSPREY_BIN="$(CURDIR)/$(BIN)" bash scripts/mobile/test-flutter-impeller.sh

## inbox: The Android goldens, tools and smoke run for the inbox app.
# The goldens need the runtime archives the build makes, so they are ordered by a recipe line rather
# than listed as a sibling prerequisite: under `make -j` siblings may run at once, and the corpus would
# race the archive it links.
inbox: _android-inbox
	$(MAKE) _test_android_goldens
	OSPREY_BIN="$(CURDIR)/$(BIN)" bash scripts/mobile/test-android.sh
	OSPREY_ANDROID_SKIP_BUILD=1 bash src/osprey/examples/mobile/android/run.sh --smoke

## tally: Tally on the selected Android device: its view check, then its screen against
##        goldens/android (OSPREY_UPDATE_GOLDENS=1 rewrites them for review).
tally:
	bash src/toolchain/hosts/android/run.sh --view-check
	OSPREY_ANDROID_SKIP_BUILD=1 bash src/toolchain/hosts/android/run.sh --golden

## tally-headless: The same on a headless emulator selected by OSPREY_ANDROID_SERIAL.
tally-headless: tally
endif
