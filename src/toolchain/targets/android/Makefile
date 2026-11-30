# The Android apps. Recipes run from the repo root through scripts/make/forward.mk; `make help` at the
# root lists these too. Each app's tests: src/toolchain/targets/android/tests, and with no host at all, src/toolchain/targets/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: bank inbox tally

## bank: Build Talon Bank, the same Osprey Native app as the web and iOS, and open it on the Android device
##       named by OSPREY_ANDROID_SERIAL. Start its API first (`make -C src/toolchain/targets/web bank`); the
##       device reaches it on this machine through `adb reverse`.
bank:
	$(BANK_ANDROID) bash src/toolchain/hosts/android/run.sh

## inbox: Build the inbox app for Android.
inbox: _android-inbox

## tally: Build and open Tally on the Android device named by OSPREY_ANDROID_SERIAL.
tally:
	bash src/toolchain/hosts/android/run.sh
endif
