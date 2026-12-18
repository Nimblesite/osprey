# Each app's headless tests: no host, no window and no network, so they run the same on every
# platform. One target runs one app. Tests on a real host: src/toolchain/targets/macos/tests, src/toolchain/targets/windows/tests, src/toolchain/targets/ios/tests, src/toolchain/targets/ios/tests and src/toolchain/targets/android/tests.
ROOT ?= ../../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: casting packages perception

# A canary tripped in scripts/ci/canary-breaker.txt skips every recipe line and says so once
# [REPO-SPLIT-CANARY-BREAKER].
quiet_breaker = bash scripts/ci/canary-breaker.sh $@ >/dev/null ||
breaker = bash scripts/ci/canary-breaker.sh $@ ||

## casting: Two smoke journeys of Osprey Native's casting player (laid by `make downstream`), host-free:
##          a whole cast and the skins. Its full suite runs in Native's CI. [REPO-SPLIT-CANARY]
casting: _runtime
	$(quiet_breaker) $(COMPILER_BUILD)
	$(breaker) bash scripts/ci/app-smoke.sh $(BIN) . src/osprey/examples/casting/test default \
	  "a whole cast: find TVs, open a file, play, pause, seek, change volume and speed, stop and replay" \
	  "skins change the palette, never the controls"

## packages: Two smoke journeys of the package manager's CLI (Nimblesite/osprey-packages, laid by `make
##           downstream`) under GC: doctor on a healthy host and verified installed bytes. Its full suite
##           runs in its own CI. [REPO-SPLIT-CANARY]
packages: _runtime
	$(quiet_breaker) $(COMPILER_BUILD)
	$(breaker) OSPREY_E2E_COMPILER="$(abspath $(BIN))" OSPREY_E2E_MEMORY=gc bash scripts/ci/app-smoke.sh $(BIN) target/downstream/osprey-packages \
	  src/manager/cli/tests gc "dispatch: doctor on a healthy host" "fetch: installed bytes are verified"

## perception: Two smoke journeys of Perception Studio, run in its own checkout (`make downstream`):
##             every example song opens, and the note cache's SHA-256 address. Its full suite runs in
##             its own CI. [REPO-SPLIT-CANARY]
perception: _runtime
	$(quiet_breaker) $(COMPILER_BUILD)
	$(breaker) bash scripts/ci/app-smoke.sh $(BIN) target/downstream/perception src/studio/test default \
	  "every example song opens with playable tracks" "the note cache's content address is the FIPS 180-4 SHA-256 of the key"

endif
