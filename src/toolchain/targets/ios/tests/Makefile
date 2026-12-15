# Each iPhone app's tests on the simulator. One target runs one app. Recipes run from the repo root
# through scripts/make/forward.mk. Tests with no host at all: src/toolchain/targets/tests.
ROOT ?= ../../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: apps corpus corpus-arc corpus-ownership examples flutter-impeller

## flutter-impeller: Compare the Osprey Material frame on Impeller Metal with the same Dart widget on Flutter.
flutter-impeller: _runtime_ios_sim_arc
	OSPREY_BIN="$(CURDIR)/$(BIN)" bash scripts/mobile/test-ios-flutter-impeller.sh

## examples: Validate C ABI calls, language goldens and the SwiftUI simulator app: corpus and apps together.
examples: _ios-examples
	$(MAKE) _test_ios

## corpus: The whole test corpus in an iPhone simulator against the native goldens, without the apps.
corpus: _runtime_ios_sim
	$(MAKE) _test_ios_goldens

## corpus-arc, corpus-ownership: The two halves of `corpus`, one per memory mode, for parallel CI jobs.
corpus-arc: _runtime_ios_sim
	OSPREY_CORPUS_OWNERSHIP=apart $(MAKE) _test_ios_goldens

corpus-ownership: _runtime_ios_sim
	OSPREY_TARGET=ios-sim zsh src/toolchain/crates/run_test_corpus.sh ownership

## apps: The runtime memory checks, the C ABI fixture and the SwiftUI app's smoke, without the corpus.
apps: _ios-examples
	$(MAKE) _test_ios_apps
endif
