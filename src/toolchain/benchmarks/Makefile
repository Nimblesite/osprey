# Cross-language benchmarks. Recipes run from the repo root through scripts/make/forward.mk, with the root's
# configuration and private steps; `make help` at the root lists these too.
# Assignments use `?=`: editor task panels list `NAME :=` lines as targets.
ROOT ?= ../../..
ifeq ($(wildcard scripts/make/forward.mk),)
include $(ROOT)/scripts/make/forward.mk
else
override ROOT := .
include Makefile

.PHONY: bench bench-one-machine bench-page bench-osprey instruction-gate audio-gate fastapi-benchmark fastapi-benchreport

## native-bridge: Byte-exact JSON C API versus leased-storage component round trips.
##        CSV samples and p50/p99 nanoseconds; informational, not an app/framework benchmark or CI gate.
.PHONY: native-bridge
native-bridge: _runtime
	@mkdir -p target/benchmarks/native-bridge
	$(CC) $(T) -Isrc/toolchain/compiler/runtime src/toolchain/benchmarks/native_bridge.c $(RTB)/libfiber_runtime_gc.a -pthread -lm -o target/benchmarks/native-bridge/bench
	@target/benchmarks/native-bridge/bench

## fastapi-benchmark: Compare routing and IDP body binding against pinned CPython
##        FastAPI (src/osprey/packages/fastapi/tests/benchmark.cpython; GC/ARC,
##        fresh connections, five trials), then render the report with the Osprey
##        bench project src/osprey/packages/fastapi/bench. Writes
##        target/fastapi/benchmark/results.json and report.html; the last line
##        printed names the report. Informational only: NOT part of `make ci`/`make test`.
fastapi-benchmark:
	cd $(ROOT) && python3 src/osprey/packages/fastapi/tests/benchmark.cpython
	cd $(ROOT) && $(BIN) src/osprey/packages/fastapi/bench --run

## fastapi-benchreport: Re-render the HTML benchmark report from an existing
##        target/fastapi/benchmark/results.json (written by fastapi-benchmark)
##        without re-running the benchmark. Writes
##        target/fastapi/benchmark/report.html; the last line printed names it.
##        Informational only: NOT part of `make ci`/`make test`.
fastapi-benchreport:
	cd $(ROOT) && $(BIN) src/osprey/packages/fastapi/bench --run

## bench: Build, then run the cross-language performance benchmark suite
##        (Osprey vs Rust/C/C#/Dart/Codon/Blood/Rattle/OCaml/Haskell — CPU via hyperfine, peak memory via
##        /usr/bin/time). Absent toolchains are skipped. Informational only:
##        NOT part of `make ci`/`make test` (perf is noisy on shared runners).
##        Pass a name filter via BENCH_FILTER=<substr>, or time only some columns with
##        BENCH_LANGS="codon dart" (the rest keep their records). Every
##        run, on any machine, adds its own file to src/toolchain/benchmarks/results/runs/ with its
##        CPU, OS, versions, Osprey commit and settings, and the /benchmarks page's run menu lists
##        it. results/results.json keeps the newest figure for each language and program. See src/toolchain/benchmarks/README.md.
bench: build
	@zsh src/toolchain/benchmarks/run.sh $(BENCH_FILTER)

## bench-one-machine: Time every installed language in one run on one idle machine and
##        add the run to the /benchmarks page. Waits until other work uses under 5% of the CPU before timing each
##        case, and publishes nothing if the machine stays busy. Linux only; 30 runs per
##        program (BENCH_RUNS) take about 20 minutes on four cores.
bench-one-machine: build
	@BENCH_QUIET=1 BENCH_RUNS=$${BENCH_RUNS:-30} \
	  zsh src/toolchain/benchmarks/run.sh

## bench-page: Rebuild the /benchmarks page's tables from the recorded runs, timing nothing.
bench-page:
	@python3 src/toolchain/benchmarks/report.py --page

## bench-osprey: Re-time ONLY the Osprey columns — `--memory=arc`,
##        `--memory=gc`, `--memory=ownership` and wasm32 — and merge them into the results already on
##        disk. No other language is compiled, run or timed, so this is the fast
##        loop for a src/toolchain/compiler/runtime change. Every non-Osprey measurement in
##        src/toolchain/benchmarks/results/ survives byte-for-byte at the data-record level;
##        the Osprey re-run happens in a temp dir and is published only if every
##        case succeeded, so a broken build can never erase the recorded data.
##        Needs one prior `make bench` for the other languages' baseline.
##        Honours BENCH_FILTER=<substr>. See src/toolchain/benchmarks/README.md.
bench-osprey: build
	@BENCH_PARTIAL=1 zsh src/toolchain/benchmarks/run.sh $(BENCH_FILTER)

## instruction-gate: Fail when an Osprey / checked-Rust instruction ratio rises above
##        instruction-ratios.json (cachegrind, so Linux with valgrind). The required
##        CI job runs this; its ratios only go down, through instruction_gate.py --record.
instruction-gate:
	cd src/toolchain/benchmarks && python3 instruction_gate.py

## audio-gate: Time the real-time audio cases against their `cc -O2` twins and fail when an
##        Osprey / C time ratio is above its ceiling in audio-ratios.txt (target 1.25, #565).
##        Writes target/perf/audio.md. `zsh src/toolchain/benchmarks/audio_gate.sh --record`
##        lowers the ceilings. Needs hyperfine.
audio-gate: build
	zsh src/toolchain/benchmarks/audio_gate.sh

endif
