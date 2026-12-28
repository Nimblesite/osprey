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

## package-coverage: per-package source coverage — collect, then gate each one.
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
##               and declares all 888 ferroui.h functions once, each matching Clang's C11 ABI, with no warning;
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
##              "164 replies matched, 0 failed".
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

## issue-graph: Draw this repository's open-issue graph in the website's Osprey theme
##              (needs `gh auth login`). Writes target/issue-graph/graph.json and graph.svg,
##              which the /docs/issue-graph/ page inlines. Expected result:
##              "Wrote .../graph.svg: N open issues, M relationships." Out of PR CI; every
##              site deploy (each stable release) runs it. [ISSUE-GRAPH-CI]
.PHONY: issue-graph
issue-graph: $(if $(OSPREY_PREBUILT),,_runtime)
	$(COMPILER_BUILD)
	cd src/osprey/packages/issue_graph && $(abspath $(BIN)) . --run --quiet --no-warnings -- build --repo Nimblesite/osprey --width 960 \
		--out $(abspath target/issue-graph) --group-prefix area/ --priority-labels showstopper,critical \
		--css $(abspath src/toolchain/website/issue-graph/osprey.css)

## issue-graph-test: Run @osprey/issue-graph's end-to-end suite under GC and ARC against its
##                   golden, then its documentation examples. Expected result: "97 passed,
##                   0 failed" and "doctests: 110 passed, 0 failed". Out of CI. [ISSUE-GRAPH-CI]
.PHONY: issue-graph-test
issue-graph-test: build
	cd src/osprey/packages/issue_graph/tests && for memory in gc arc; do \
		$(abspath $(BIN)) . --run --memory=$$memory --quiet --no-warnings | diff - expected_output.txt || exit 1; done; rm -rf target
	$(BIN) src/osprey/packages/issue_graph --doctests

## issue-graph-models: Regenerate @osprey/issue-graph's src/models.py from models.td
##                     (needs the typediagram CLI). Expected result: "models: Success(...)". [ISSUE-GRAPH-DATA]
.PHONY: issue-graph-models
issue-graph-models: build
	cd src/osprey/packages/issue_graph && $(abspath $(BIN)) generate_models.py --run --quiet --no-warnings

endif
