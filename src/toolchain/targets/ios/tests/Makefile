# Each iPhone app's tests on the simulator. One target runs one app. Recipes run from the repo root
# through scripts/make/forward.mk. Tests with no host at all: src/toolchain/targets/tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: apps bank corpus examples inbox tally tally-headless flutter-impeller

## bank: Talon Bank's journey (app/self-test.json, the file every host plays) in the iPhone simulator against a
##       fresh backend, each shot compared with app/goldens/ios. The backend runs natively, so it links the runtime.
bank: _runtime
	$(BANK_LEDGER) env $(BANK_IOS) bash src/toolchain/hosts/swift/ios.sh ios-sim --journey

## examples: Validate C ABI calls, language goldens and the SwiftUI simulator app: corpus and apps together.
examples: _ios-examples
	$(MAKE) _test_ios

## corpus: The whole test corpus in an iPhone simulator against the native goldens, without the apps.
corpus: _runtime_ios_sim
	$(MAKE) _test_ios_goldens

## apps: The runtime memory checks, the C ABI fixture and the SwiftUI app's smoke, without the corpus.
apps: _ios-examples
	$(MAKE) _test_ios_apps

## flutter-impeller: Compare the Osprey Material frame on Impeller Metal with the same Dart widget on Flutter.
flutter-impeller: _runtime_ios_sim_arc
	OSPREY_BIN="$(CURDIR)/$(BIN)" bash scripts/mobile/test-ios-flutter-impeller.sh

## inbox: Smoke-test the built inbox app on iOS.
inbox: _ios-inbox
	OSPREY_IOS_SKIP_BUILD=1 bash src/osprey/examples/mobile/ios/run.sh --smoke

## tally: Tally's view check on the SwiftUI host in an iPhone simulator, with its window open.
tally:
	open -a Simulator
	$(MAKE) -f src/toolchain/targets/ios/tests/Makefile tally-headless

## tally-headless: Tally's screen against goldens/ios, then its view check with no Simulator window
##                 (OSPREY_UPDATE_GOLDENS=1 rewrites them for review).
# The picture leaves the app running, so the view check also exercises its restart.
tally-headless:
	OSPREY_SWIFT_APP=src/osprey/examples/tally OSPREY_IOS_NAME=Tally OSPREY_IOS_ID=org.ospreylang.tally \
		bash src/toolchain/hosts/swift/ios.sh ios-sim --golden --view-check
endif
