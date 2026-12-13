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
	node scripts/packages/verify-vendored-upstreams.mjs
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
.PHONY: ferroui-test
ferroui-test: build
	$(MAKE) _test_ferroui
	$(MAKE) _coverage_check_ferroui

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

## vendored-upstreams: Fetch each pinned upstream's trees (no blobs, no clone) and
##   check every vendored Flutter, go_router, url_launcher, window_size and
##   platform-interface file against its upstream Git blob. Expect
##   "Vendored upstreams: 833 files blob-identical". [PACKAGE-LICENSES]
.PHONY: vendored-upstreams
vendored-upstreams:
	node scripts/packages/verify-vendored-upstreams.mjs

## flutter-adaptive-reference: Run Bookstore's upstream adaptive widget and package suites on Flutter.
.PHONY: flutter-adaptive-reference
flutter-adaptive-reference: vendored-upstreams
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

## issue-graph: Draw this repository's open-issue graph in the website's Osprey theme
##              (needs `gh auth login`). Writes target/issue-graph/graph.json and graph.svg,
##              which the /docs/issue-graph/ page inlines. Expected result:
##              "Wrote .../graph.svg: N open issues, M relationships." Out of PR CI; every
##              site deploy (each stable release) runs it. [ISSUE-GRAPH-CI]
.PHONY: issue-graph
issue-graph: _runtime
	cargo build --manifest-path src/toolchain/Cargo.toml --release -p osprey-cli
	cd src/osprey/packages/issue_graph && $(abspath $(BIN)) . --run --quiet --no-warnings -- build --repo Nimblesite/osprey --width 960 \
		--out $(abspath target/issue-graph) --group-labels showstopper,critical,bug --priority-labels showstopper,critical \
		--css $(abspath src/toolchain/website/issue-graph/osprey.css)

## issue-graph-test: Run @osprey/issue-graph's end-to-end suite under GC and ARC against its
##                   golden, then its documentation examples. Expected result: "91 passed,
##                   0 failed" and "doctests: 110 passed, 0 failed". Out of CI. [ISSUE-GRAPH-CI]
.PHONY: issue-graph-test
issue-graph-test: build
	cd src/osprey/packages/issue_graph && for memory in gc arc; do \
		$(abspath $(BIN)) tests --run --memory=$$memory --quiet --no-warnings | diff - tests/expected_output.txt || exit 1; done; rm -rf target
	$(BIN) src/osprey/packages/issue_graph --doctests

## issue-graph-models: Regenerate @osprey/issue-graph's src/models.py from models.td
##                     (needs the typediagram CLI). Expected result: "models: Success(...)". [ISSUE-GRAPH-DATA]
.PHONY: issue-graph-models
issue-graph-models: build
	cd src/osprey/packages/issue_graph && $(abspath $(BIN)) generate_models.py --run --quiet --no-warnings

## flutter-upstream-suites: Run the pinned Flutter Material and widget suites under GC and ARC (SUITE=material/divider_test.dart).
.PHONY: flutter-upstream-suites
flutter-upstream-suites: build vendored-upstreams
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
