# Package and registry targets run from the repo root through scripts/make/forward.mk, with the root's
# configuration and private steps; `make help` at the root lists these too.
# Assignments use `?=`: editor task panels list `NAME :=` lines as targets.
ROOT ?= ../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: package-coverage package-checks package-coverage-record

## package-coverage: per-package source coverage — collect, then gate all 24.
##                   Reruns each src/osprey/packages/<name>/tests suite with `osprey test
##                   --coverage-json` and enforces every threshold under
##                   projects.packages (90% floor, one report per package).
package-coverage: build
	$(MAKE) _test_packages
	$(MAKE) _coverage_check_packages

## package-checks: Package licences. Expect every bundle to match
##   src/osprey/packages/license-audit.json and the licence tests to pass. The package manager's
##   hashing, workspace and registry suites run in Nimblesite/osprey-packages. [REPO-SPLIT]
package-checks: build
	node scripts/packages/verify-package-licenses.mjs
	node --test scripts/packages/test-package-licenses.mjs

## package-coverage-record: Write dated measurements to
##   target/coverage/packages/measurements.json; coverage-thresholds.json stays
##   byte-identical. Stale evidence records `null`; a failed gate exits nonzero.
package-coverage-record:
	python3 scripts/packages/package_coverage.py --record-measurements

## ferroui-test: @osprey/ferroui, FerroUI's own Osprey bindings at scripts/ferroui-capi-version, against
##               libferroui_capi: the package is exactly what scripts/ferroui-bindings.py makes of upstream
##               and declares all 633 ferroui.h functions once, each matching Clang's C11 ABI, with no warning;
##               its suite passes under GC and ARC headless (window PNG == tests/goldens/<os>/window.png;
##               FERROUI_UPDATE_GOLDENS=1 rewrites it) and, on a Mac, windowed with its menus read back from
##               AppKit, at the projects.ferroui coverage floor. Expect "@osprey/ferroui: 99.xx%". [FERROUI-RAW]
.PHONY: ferroui-test ferroui-capi-dist
ferroui-test: build
	$(MAKE) _test_ferroui
	$(MAKE) _coverage_check_ferroui

## ferroui-capi-dist: Pack libferroui_capi, ferroui.h and FerroUI's licence for this system into
##                    dist/ferroui-capi-$(VERSION)-<platform>.tar.gz (+ .sha256), as the release ships to brew/scoop.
ferroui-capi-dist:
	bash scripts/ci/ferroui-capi-dist.sh "$(VERSION)" dist

## fastapi-e2e: Compile the Python flavor FastAPI port under GC and ARC in
##              parallel; verify real HTTP routing, errors, bodies and headers.
.PHONY: fastapi-e2e
fastapi-e2e:
	cd $(ROOT) && python3 src/osprey/packages/fastapi/tests/e2e.cpython

## express-e2e: Compile the Express examples under GC and ARC, serve them
##              natively and compare every reply over real HTTP with what the
##              pinned real Express replied to the same files. Expected result:
##              "52 replies matched, 0 failed".
.PHONY: express-e2e
express-e2e:
	cd $(ROOT) && node src/osprey/packages/express/tests/e2e.mjs

## express-bench: Serve the Express examples from Osprey (GC and ARC) and from
## real Express on Node.js, time the same requests against each over loopback,
## and print a table. Results: target/express/benchmark/results.json.
.PHONY: express-bench
express-bench:
	cd $(ROOT) && node src/osprey/packages/express/oracle/bench.mjs

## express-oracle: Re-record tests/examples.expected.json from the pinned real
##                 Express on Node.js (development only; CI compares with the
##                 committed recording).
.PHONY: express-oracle
express-oracle:
	cd $(ROOT)/src/osprey/packages/express/oracle && npm ci --no-audit --no-fund && node record.mjs

FLUTTER_UPSTREAM ?= ../flutter-upstream
FLUTTER_TEST_REVISION := d3dd271dd42ddc96885bbb1a085665a12dd3a290

## flutter-test-source: Compare vendored widget tests and helpers with their original Git blobs.
.PHONY: flutter-test-source
flutter-test-source:
	@set -eu; base=src/osprey/packages/flutter_test/tests; \
	for file in "$$base"/material/*.dart "$$base"/widgets/*.dart "$$base"/LICENSE; do \
	  rel=$${file#"$$base"/}; upstream=packages/flutter/test/$$rel; \
	  if [ "$$rel" = LICENSE ]; then upstream=packages/flutter/LICENSE; fi; \
	  expected=$$(git -C "$(FLUTTER_UPSTREAM)" rev-parse --verify "$(FLUTTER_TEST_REVISION):$$upstream"); \
	  test "$$(git hash-object --no-filters "$$file")" = "$$expected" || { echo "Flutter source differs: $$rel" >&2; exit 1; }; \
	done

## flutter-library-source: Verify the complete Dart source inventory of the verbatim Flutter libraries.
.PHONY: flutter-library-source
flutter-library-source:
	@set -eu; for package in flutter flutter_test; do \
	  upstream=packages/$$package/lib; local=src/osprey/$$upstream; \
	  tree=$$(git -C "$(FLUTTER_UPSTREAM)" ls-tree -r "$(FLUTTER_TEST_REVISION)" -- "$$upstream"); \
	  paths=$$(printf '%s\n' "$$tree" | awk -F '\t' '$$2 ~ /\.dart$$/ { print $$2 }' | LC_ALL=C sort); \
	  actual=$$(cd src/osprey && find "$$upstream" -type f -name '*.dart' | LC_ALL=C sort); \
	  test -n "$$paths" && test "$$actual" = "$$paths" || { echo "Flutter Dart source inventory differs: $$package" >&2; exit 1; }; \
	  expected=$$(printf '%s\n' "$$tree" | awk '$$NF ~ /\.dart$$/ { print $$3 }'); \
	  actual=$$(printf '%s\n' "$$tree" | awk -F '\t' '$$2 ~ /\.dart$$/ { print "src/osprey/" $$2 }' | git hash-object --stdin-paths --no-filters); \
	  test "$$actual" = "$$expected" || { echo "Flutter Dart source content differs: $$local" >&2; exit 1; }; \
	done

## flutter-adaptive-reference: Run Bookstore's upstream adaptive widget and package suites on Flutter.
.PHONY: flutter-adaptive-reference
flutter-adaptive-reference: flutter-test-source
	bash scripts/tests/flutter-adaptive-reference.sh "$(FLUTTER_UPSTREAM)" "$(FLUTTER_TEST_REVISION)"

FLUTTER_SAMPLES ?= target/flutter-hello/flutter-samples
BOOKSTORE_REVISION := 0bb92c1cb5da8fb3eeb379ec1e38fd6202e190c4

## bookstore-source: Compare Bookstore application sources with the pinned flutter/samples clone.
.PHONY: bookstore-source
bookstore-source:
	@set -eu; app=src/osprey/examples/bookstore; upstream=navigation_and_routing; \
	expected=$$(git -C "$(FLUTTER_SAMPLES)" ls-tree -r --name-only "$(BOOKSTORE_REVISION):$$upstream" lib); \
	actual=$$(cd "$$app" && find lib -type f | LC_ALL=C sort); \
	test -n "$$expected" && test "$$expected" = "$$actual" || { echo 'Bookstore source inventory differs' >&2; exit 1; }; \
	for rel in $$expected test/library_test.dart; do \
	  blob=$$(git -C "$(FLUTTER_SAMPLES)" rev-parse --verify "$(BOOKSTORE_REVISION):$$upstream/$$rel"); \
	  test "$$(git hash-object --no-filters "$$app/$$rel")" = "$$blob" || { echo "Bookstore source differs: $$rel" >&2; exit 1; }; \
	done

## bookstore-mobile-reference: Run the original Bookstore navigation journey on a stock Flutter device (DEVICE=<id>).
.PHONY: bookstore-mobile-reference
bookstore-mobile-reference:
	bash scripts/mobile/test-bookstore-reference.sh "$(DEVICE)"

## flutter-upstream-suites: Run the pinned Flutter Material and widget suites under GC and ARC (SUITE=material/divider_test.dart).
.PHONY: flutter-upstream-suites
flutter-upstream-suites: build flutter-library-source
	bash scripts/tests/flutter-upstream-suites.sh "$(BIN)" "$(SUITE)" "$(FLUTTER_UPSTREAM)" "$(FLUTTER_TEST_REVISION)"

## flutter-test: Run the Dart-flavor @osprey/flutter and @osprey/flutter_test
##               widget test suites under both GC and ARC. [FLAVOR-DART-FLUTTER-TEST]
.PHONY: flutter-test
flutter-test: build
	$(BIN) src/osprey/packages/flutter/tests --run --quiet --no-warnings | diff - src/osprey/packages/flutter/tests/expected_output.txt
	$(BIN) src/osprey/packages/flutter/tests --memory=arc --run --quiet --no-warnings | diff - src/osprey/packages/flutter/tests/expected_output.txt
	$(BIN) src/osprey/packages/flutter_test/tests --run
	$(BIN) src/osprey/packages/flutter_test/tests --memory=arc --run

endif
