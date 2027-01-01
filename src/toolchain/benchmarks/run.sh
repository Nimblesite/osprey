#!/usr/bin/env zsh
# Cross-language benchmark harness for Osprey.
#
# For every case under src/toolchain/benchmarks/cases/<name>/, compiles each language's
# implementation to a NATIVE binary ONCE, verifies its output byte-for-byte
# against expected.txt (a broken program is never timed), then measures:
#   * CPU time   — hyperfine (warmup + many runs, statistical mean/stddev)
#   * Peak memory — /usr/bin/time RSS (max over a few runs)
# Absent toolchains (rustc/ghc/ocamlopt/cc) are skipped and reported, so the
# suite runs today with whatever is installed and lights up the rest later.
#
# Mirrors the conventions of src/toolchain/crates/run_test_corpus.sh (zsh, set -u, ROOT from
# the script path). Results land in src/toolchain/benchmarks/results/, where raw.jsonl and the
# two rendered reports are TRACKED — only bin/ and hf/ are gitignored.
#
# Usage: run.sh [name-filter]
#   BENCH_PARTIAL=1              Osprey columns only (`make -C src/toolchain/benchmarks bench-osprey`): times
#                                the Osprey backends in a temp dir and merges
#                                them into src/toolchain/benchmarks/results/, leaving every
#                                other language's recorded numbers untouched.
#   BENCH_LANGS    (default all) space-separated columns to time; the rest keep
#                                their recorded numbers, as with BENCH_PARTIAL.
#   BENCH_CHECK=1                build every program and check its answer; time and publish nothing
#   BENCH_STRICT=1               a column whose toolchain is absent is an error, not a skip
#   BENCH_WARMUP   (default 3)   warmup runs per command
#   BENCH_MINRUNS  (default 10)  minimum timed runs per command
#   BENCH_RUNS     (unset)       exactly this many timed runs per command instead,
#                                so the length of a whole run can be planned
#   BENCH_QUIET=1                 wait for an idle machine before timing each case (Linux)
#   BENCH_BUILD_JOBS (default 4) cases built at once, before any timing starts
#   BENCH_OUT      (default src/toolchain/benchmarks/results)  results directory
#   BENCH_MEMRUNS  (default 3)   memory-sampling runs per command
set -u

BENCHDIR=${0:A:h}
ROOT=${BENCHDIR}/../../..
ROOT=${ROOT:A}
OSP=$ROOT/target/release/osprey
CASEDIR=$BENCHDIR/cases
OUT=${BENCH_OUT:-$BENCHDIR/results}
OUT=${OUT:A}
FILTER=${1:-}
PARTIAL=${BENCH_PARTIAL:-0}
# Every run stages outside the published directory, including unfiltered runs:
# missing tools, skips, failed builds and interruptions cannot erase baselines.
RUNOUT=$(mktemp -d "${TMPDIR:-/tmp}/osprey-bench-merge.XXXXXX") || exit 1
trap 'rm -rf "$RUNOUT"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
TMP=$RUNOUT/tmp
BINDIR=$RUNOUT/bin
HFDIR=$RUNOUT/hf
RAW=$RUNOUT/raw.jsonl

WARMUP=${BENCH_WARMUP:-3}
MINRUNS=${BENCH_MINRUNS:-10}
MEMRUNS=${BENCH_MEMRUNS:-3}
RUNS_FLAG=(--min-runs "$MINRUNS")
# Recorded with the run: how it was timed, and how busy the machine was before it began.
export BENCH_TIMED="${BENCH_RUNS:-at least $MINRUNS}" BENCH_WARMED="$WARMUP" BENCH_LOAD="$(uptime | sed 's/.*load averages*: *//')"
[[ -n "${BENCH_RUNS:-}" ]] && RUNS_FLAG=(--runs "$BENCH_RUNS")
# The deep-recursion workload needs more than Wasmtime's default call-stack
# budget. Use the same explicit 4 MiB budget for every language's wasm column.
WASM_STACK_BYTES=4194304

# Language order is the report's column order. "Speed of light" baselines (C,
# Rust) first after Osprey so the gap to Osprey reads left-to-right. `osprey-gc`
# and `osprey-arc` are the SAME .osp compiled with the tracing-GC (--memory=gc)
# and Perceus ARC (--memory=arc) backends. ARC leads because it reclaims memory
# at Rust's footprint. Every native Osprey column names its backend.
# `osprey-ownership` is the same source again under compile-time ownership
# (--memory=ownership, [MEM-OWNERSHIP-STATIC]): one proved owner per value, no
# reference counts, no collector.
# `rust-checked` is the SAME .rs built with `-C overflow-checks=on`: Osprey
# checks every integer operation (spec 0037), so this is the like-for-like
# baseline; plain `rust` and `c` run unchecked arithmetic.
LANGS=(osprey-arc osprey-gc osprey-ownership rust rust-checked c csharp dart typescript codon blood rattle ocaml haskell osprey-wasm rust-wasm c-wasm)
if [[ "$PARTIAL" == 1 ]]; then
  LANGS=(osprey-arc osprey-gc osprey-ownership osprey-wasm)
fi
[[ -n "${BENCH_LANGS:-}" ]] && LANGS=(${=BENCH_LANGS})
typeset -A EXT
EXT=(osprey-arc osp  osprey-gc osp  osprey-ownership osp  rust rs  rust-checked rs  c c  csharp cs  dart dart  typescript ts  codon codon  blood blood  rattle rs
     ocaml ml  haskell hs  osprey-wasm osp  rust-wasm rs  c-wasm c)

have() { command -v "$1" >/dev/null 2>&1 }
# Codon's installer puts the compiler in ~/.codon/bin without touching PATH.
have codon || path+=("$HOME/.codon/bin")
export RATTLE_HOME=${RATTLE_HOME:-/opt/rattle}

# WebAssembly: the *-wasm langs cross-compile the SAME sources to wasm32-wasip1
# and run them under wasmtime, so the wasm column is the cost of the identical
# program on a portable VM (OCaml/Haskell have no stock wasm path, so they have
# no wasm column). WASI sysroot for the C/clang path — override OSPREY_WASI_SYSROOT.
WASI_SYSROOT=${OSPREY_WASI_SYSROOT:-}
if [[ -z "$WASI_SYSROOT" ]]; then
  for d in /opt/homebrew/opt/wasi-libc/share/wasi-sysroot \
           /usr/local/opt/wasi-libc/share/wasi-sysroot \
           /opt/wasi-sdk/share/wasi-sysroot "${WASI_SDK_PATH:-}/share/wasi-sysroot" \
           /usr/share/wasi-sysroot; do
    [[ -n "$d" && -d "$d" ]] && { WASI_SYSROOT=$d; break }
  done
fi
# A *-wasm "binary" is a tiny wrapper that runs the module under wasmtime, so the
# oracle/hyperfine/rss machinery drives it unchanged (stdin is inherited).
wasm_wrap() { printf '#!/bin/sh\nexec wasmtime run -W max-wasm-stack=%s "%s.wasm" "$@"\n' "$WASM_STACK_BYTES" "$1" > "$1"; chmod +x "$1" }

# toolchain_ok <lang> — is the compiler for <lang> installed? (wasm langs also
# need wasmtime + a wasm backend; c-wasm needs a wasi-sdk that ships compiler-rt,
# probed once into CWASM_OK because stock clang+wasi-libc often lacks it.)
toolchain_ok() {
  case "$1" in
    osprey-gc|osprey-arc|osprey-ownership) [[ -x "$OSP" ]] ;;
    rust|rust-checked) have rustc ;;
    c)       have cc ;;
    csharp)  have dotnet ;;
    dart)    have dart ;;
    typescript) have node ;;
    codon)   have codon ;;
    blood)   have blood ;;
    rattle)  [[ -x "$RATTLE_HOME/rattle" ]] ;;
    ocaml)   have ocamlopt ;;
    haskell) have ghc ;;
    osprey-wasm) [[ -x "$OSP" ]] && have wasmtime && [[ -f "$ROOT/src/toolchain/compiler/lib/libosprey_runtime_wasm_arc.a" ]] ;;
    rust-wasm)   have rustc && have wasmtime && rustup target list 2>/dev/null | grep -q 'wasm32-wasip1 (installed)' ;;
    c-wasm)      [[ "${CWASM_OK:-0}" == 1 ]] ;;
  esac
}

# build <lang> <casedir> <name> <out-binary> — compile to a native binary.
# An Osprey case that shares `shared/bench.osp` carries an osprey.toml beside it
# ([MODULES-MODEL]); that project directory IS the compiler input, and the
# manifest's `name` is the case name so the artifact lands where the script
# expects it.
build() {
  local lang=$1 dir=$2 name=$3 out=$4
  local input="${name}.osp"
  [[ -f "$dir/osprey.toml" ]] && input=.
  case "$lang" in
    osprey-gc)  ( cd "$dir" && "$OSP" "$input" --memory=gc --compile >/dev/null 2>&1 ) && mv -f "$dir/$name" "$out" ;;
    osprey-arc) ( cd "$dir" && "$OSP" "$input" --memory=arc --compile >/dev/null 2>&1 ) && mv -f "$dir/$name" "$out" ;;
    osprey-ownership) ( cd "$dir" && "$OSP" "$input" --memory=ownership --compile >/dev/null 2>"$TMP/ownership_$name.txt" ) && mv -f "$dir/$name" "$out" ;;
    rust)    rustc -C opt-level=3 -C overflow-checks=off -o "$out" "$dir/$name.rs" 2>/dev/null ;;
    rust-checked) rustc -C opt-level=3 -C overflow-checks=on -o "$out" "$dir/$name.rs" 2>/dev/null ;;
    c)       cc -O2 -o "$out" "$dir/$name.c" -lm 2>/dev/null ;;
    # C# via NativeAOT (dotnet publish): a real native binary, the fair
    # comparison against the other AOT columns. One throwaway SDK project per
    # case in $TMP, with the shared Seed.cs beside it; the published binary is
    # moved to $out.
    csharp)  csd="$TMP/cs_$name" && rm -rf "$csd" && mkdir -p "$csd" && \
             cp "$dir/$name.cs" "$csd/Program.cs" && cp "$BENCHDIR/shared/Seed.cs" "$csd/" && \
             printf '%s\n' '<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net10.0</TargetFramework><PublishAot>true</PublishAot><OptimizationPreference>Speed</OptimizationPreference><InvariantGlobalization>true</InvariantGlobalization><Nullable>disable</Nullable><AssemblyName>bench</AssemblyName></PropertyGroup></Project>' > "$csd/bench.csproj" && \
             ( cd "$csd" && dotnet publish -c Release -o out --nologo -v q >/dev/null 2>&1 ) && \
             mv -f "$csd/out/bench" "$out" ;;
    dart)    dart compile exe "$dir/$name.dart" -o "$out" >/dev/null 2>&1 ;;
    # TypeScript runs on Node.js, which strips the types and runs the file: there
    # is no ahead-of-time build, so the "binary" is a wrapper and the timed run
    # includes Node's start-up and JIT warm-up, as a wasm column includes Wasmtime's.
    typescript) printf '#!/bin/sh\nexec node "%s" "$@"\n' "$dir/$name.ts" > "$out" && chmod +x "$out" ;;
    codon)   codon build -release -exe -o "$out" "$dir/$name.codon" >/dev/null 2>&1 ;;
    # Blood builds packages: one throwaway package per case, with the shared seed module beside it.
    blood)   local package="$TMP/blood_$name" && mkdir -p "$package" && \
             cp "$dir/$name.blood" "$package/main.blood" && \
             cp "$BENCHDIR/shared/package.blood" "$BENCHDIR/shared/seed.blood" "$package/" && \
             ( cd "$package" && blood build --release -o "$out" >"$TMP/blood_$name.txt" 2>&1 ) ;;
    # Rattle compiles the Rust program itself, in its Rust dialect. build.sh takes one file, so the
    # shared files a program includes are written into it.
    rattle)  { echo '#![dialect(Rust)]'
               awk -F'"' -v dir="$dir" '/^include!/ { while ((getline line < (dir "/" $2)) > 0) print line; next } { print }' "$dir/$name.rs"
             } > "$TMP/rattle_$name.rt" && \
             "$RATTLE_HOME/build.sh" "$TMP/rattle_$name.rt" "$out" -O3 >"$TMP/rattle_$name.txt" 2>&1 ;;
    ocaml)   cp "$dir/$name.ml" "$TMP/$name.ml" && \
             ( cd "$TMP" && ocamlopt -O3 -unsafe -o "$out" "$name.ml" >/dev/null 2>&1 ) ;;  # compile a copy: ocamlopt litters .cmi/.cmx/.o beside the source
    # Full laziness builds a repeated constant workload once: binarytrees made 1 tree, not 1,200.
    haskell) ghc -O2 -fno-full-laziness -outputdir "$TMP/hs_$name" -o "$out" "$dir/$name.hs" >/dev/null 2>&1 ;;
    # --- wasm32-wasip1 cross-builds, run via the wasm_wrap wrapper. A case that
    #     uses a non-portable builtin (input/random/fibers) fails to link here and
    #     is reported as wasm-incompatible (a skip, not a hard failure). ---
    osprey-wasm) ( cd "$dir" && "$OSP" "$input" --target=wasm32 --compile -o "$out.wasm" >/dev/null 2>&1 ) && wasm_wrap "$out" ;;
    rust-wasm)   rustc --target wasm32-wasip1 -C opt-level=3 -o "$out.wasm" "$dir/$name.rs" 2>/dev/null && wasm_wrap "$out" ;;
    c-wasm)      clang --target=wasm32-wasip1 --sysroot="$WASI_SYSROOT" -O2 -o "$out.wasm" "$dir/$name.c" 2>/dev/null && wasm_wrap "$out" ;;
  esac
}

# peak_rss <binary> — max resident set size in bytes over MEMRUNS runs.
peak_rss() {
  local bin=$1 best=0 v
  for _ in $(seq 1 $MEMRUNS); do
    if [[ "$(uname)" == Darwin ]]; then
      /usr/bin/time -l "$bin" <"$MODE0" >/dev/null 2>"$TMP/mem.txt"
      v=$(awk '/maximum resident set size/ {print $1}' "$TMP/mem.txt")
    else
      /usr/bin/time -v "$bin" <"$MODE0" >/dev/null 2>"$TMP/mem.txt"
      v=$(awk -F: '/Maximum resident set size/ {gsub(/ /,"",$2); print $2*1024}' "$TMP/mem.txt")
    fi
    [[ -n "$v" && "$v" -gt "$best" ]] && best=$v
  done
  print -r -- "$best"
}

# json_row — append one {case,lang,...} record to the raw results log.
json_row() {
  printf '{"case":"%s","lang":"%s","status":"%s","output":"%s","expected":"%s","rss":%s%s}\n' \
    "$1" "$2" "$3" "$4" "$5" "${6:-0}" "${7:+,\"peak_live_bytes\":$7}" >> "$RAW"
}

if [[ "$PARTIAL" == 1 && ! -f "$OUT/raw.jsonl" ]]; then
  echo "FATAL: bench-osprey needs existing results at $OUT; run 'make -C src/toolchain/benchmarks bench' first." >&2
  exit 1
fi
mkdir -p "$TMP" "$BINDIR" "$HFDIR"; : > "$RAW"

# Benchmark input modes. A case may read its first stdin line to pick a token
# seed: "0" => a fixed seed (fully deterministic — what we time and oracle), "1"
# => a fresh cryptographically-secure seed (same workload, unpredictable data).
# We always feed MODE0 so the suite is reproducible AND so a case that calls
# input() never blocks on a tty. `BENCH_RANDOM=1` adds a randomized demo pass.
MODE0="$TMP/mode_const"; print -- "0" > "$MODE0"
MODE1="$TMP/mode_rand";  print -- "1" > "$MODE1"

# Probe c-wasm once: stock clang + wasi-libc frequently lacks the wasm
# compiler-rt builtins, so confirm a trivial module actually links (and runs)
# before offering the column — otherwise it's reported ABSENT, not failing.
CWASM_OK=0
if have clang && have wasmtime && [[ -n "$WASI_SYSROOT" ]]; then
  print 'int main(void){return 0;}' > "$TMP/cwasm_probe.c"
  clang --target=wasm32-wasip1 --sysroot="$WASI_SYSROOT" -O2 \
        -o "$TMP/cwasm_probe.wasm" "$TMP/cwasm_probe.c" 2>/dev/null && CWASM_OK=1
fi

# The bench MUST time the CURRENT sources, never a stale artifact. Rebuild the
# C runtime archives (memory_{ownership,gc,arc}.c live here — the backend picked
# by --memory=) AND the release compiler up front, so a code change is always
# reflected in the numbers. Both steps are incremental, so this is ~seconds when
# nothing changed. Escape hatch: BENCH_NO_BUILD=1 times whatever is already built.
if [[ "${BENCH_NO_BUILD:-0}" != 1 ]]; then
  echo "==> rebuilding osprey (C runtime archives + release compiler) so the bench times CURRENT sources"
  ( cd "$ROOT" && make _runtime ) || { echo "FATAL: C runtime archive build failed" >&2; exit 1; }
  ( cd "$ROOT" && cargo build --manifest-path src/toolchain/Cargo.toml --release --workspace -q ) || { echo "FATAL: release compiler build failed" >&2; exit 1; }
fi

if [[ ! -x "$OSP" ]]; then
  echo "FATAL: osprey binary not found at $OSP — run 'make build' first (or unset BENCH_NO_BUILD)." >&2
  exit 1
fi

echo "==> toolchains:"
for l in $LANGS; do printf '    %-8s %s\n' "$l" "$(toolchain_ok $l && echo present || echo ABSENT)"; done
if [[ "${BENCH_STRICT:-0}" == 1 ]]; then
  for l in $LANGS; do toolchain_ok $l || { echo "FATAL: no toolchain for $l" >&2; exit 1; }; done
fi
echo "==> warmup=$WARMUP min-runs=$MINRUNS mem-runs=$MEMRUNS"

# cpu_ticks, then cpu_since <ticks>: the percent of all CPU time used since, then the
# percent taken by other virtual machines (Linux /proc/stat).
cpu_ticks() { awk '/^cpu /{print $2+$3+$4+$7+$8, $9, $2+$3+$4+$5+$6+$7+$8+$9}' /proc/stat }
cpu_since() { print -r -- "$1 $(cpu_ticks)" | awk '{t=$6-$3; if (t<1) t=1; printf "%.1f %.1f\n", 100*($4-$1)/t, 100*($5-$2)/t}' }

# wait_quiet — BENCH_QUIET=1 [BENCH-QUIET]: time nothing until everything else on this
# machine uses under 5% of its CPU for a second. Gives up after a minute.
QUIET_LOG=$TMP/quiet.txt; STOLEN_LOG=$TMP/stolen.txt
wait_quiet() {
  local before now
  for _ in {1..60}; do
    before=$(cpu_ticks); sleep 1; now=$(cpu_since "$before")
    if (( ${now% *} < 5 )); then print -r -- "${now% *}" >> "$QUIET_LOG"; return 0; fi
  done
  echo "FATAL: this machine stayed busy (${now% *}% CPU) for a minute; nothing published" >&2
  return 1
}
if [[ "${BENCH_QUIET:-0}" == 1 && ! -r /proc/stat ]]; then
  echo "FATAL: BENCH_QUIET needs Linux's /proc/stat" >&2; exit 1
fi

# build_case <dir> <name> — build every installed language, one after another because the
# Osprey backends write the same file name, and record `lang built|failed` per line.
build_case() {
  local lang
  for lang in $LANGS; do
    toolchain_ok "$lang" && [[ -f "$1/$2.${EXT[$lang]}" ]] || continue
    build "$lang" "$1" "$2" "$BINDIR/$2__$lang" && echo "$lang built" || echo "$lang failed"
  done > "$TMP/built_$2.txt"
}

typeset -a CASES; CASES=()
for dir in $CASEDIR/*/(/); do
  name=${${dir%/}:t}
  [[ -n "$FILTER" && "$name" != *"$FILTER"* ]] && continue
  [[ -f "$dir/expected.txt" ]] || { echo "SKIP $name (no expected.txt)"; continue }
  CASES+=("$name")
done

# Build everything first, several cases at a time, so no compiler runs beside a timing.
echo "==> building ${#CASES} cases"
typeset -a building; building=()
for name in $CASES; do
  build_case "$CASEDIR/$name" "$name" &
  building+=($!)
  if (( ${#building} >= ${BENCH_BUILD_JOBS:-4} )); then wait $building[1]; shift building; fi
done
wait

fail=0
for name in $CASES; do
  dir=$CASEDIR/$name
  expected=$(<"$dir/expected.txt"); expected=${expected//[[:space:]]/}
  echo "\n==> $name  (expected: $expected)"

  typeset -a hf_args; hf_args=()
  typeset -a ok_pairs; ok_pairs=()
  for lang in $LANGS; do
    src="$dir/$name.${EXT[$lang]}"
    toolchain_ok "$lang" || continue
    [[ -f "$src" ]] || { echo "    $lang: no source"; continue }
    bin="$BINDIR/${name}__${lang}"
    if ! grep -qx "$lang built" "$TMP/built_$name.txt"; then
      # A wasm build that fails = the case uses a non-portable builtin: skip it,
      # don't fail the suite. A native build failure is a real error.
      case "$lang" in
        *-wasm) echo "    $lang: not wasm-compatible (skipped)"; json_row "$name" "$lang" "wasm_incompatible" "" "$expected" ;;
        # A program the checker refuses has no single-owner build: record the
        # refusal and its diagnostics, as the wasm column records a missing builtin.
        osprey-ownership) if grep -q "\[MEM-OWNERSHIP-STATIC\]" "$TMP/ownership_$name.txt"; then
            echo "    $lang: refused by the ownership check (skipped)"; sed "s/^/      /" "$TMP/ownership_$name.txt"
            json_row "$name" "$lang" "ownership_refused" "" "$expected"
          else echo "    $lang: BUILD FAILED"; json_row "$name" "$lang" "build_failed" "" "$expected"; fail=1; fi ;;
        *)      echo "    $lang: BUILD FAILED"; [[ -f "$TMP/${lang}_$name.txt" ]] && sed "s/^/      /" "$TMP/${lang}_$name.txt"
                json_row "$name" "$lang" "build_failed" "" "$expected"; fail=1 ;;
      esac
      continue
    fi
    # Read the tracked heap during the correctness run. RSS and timing runs
    # keep the same uninstrumented environment as the other languages.
    typeset -a run_env=()
    backend=${lang#osprey-}
    peak=""
    if [[ $lang == osprey-arc || $lang == osprey-ownership ]]; then
      run_env=("OSPREY_${(U)backend}_DEBUG=1")
    fi
    if ! actual=$(env "${run_env[@]}" "$bin" <"$MODE0" 2>"$TMP/oracle.err"); then
      echo "    $lang: correctness run failed"; cat "$TMP/oracle.err" >&2; fail=1; continue
    fi
    if (( ${#run_env} )); then
      peak=$(sed -n "s/^\\[osp-$backend\\] peak_live_bytes=\\([0-9][0-9]*\\)$/\\1/p" "$TMP/oracle.err")
      [[ $peak == <-> ]] || { echo "    $lang: missing or duplicate peak measurement"; fail=1; continue; }
    fi
    actual=${actual//[[:space:]]/}
    if [[ "$actual" != "$expected" ]]; then
      echo "    $lang: WRONG OUTPUT ($actual != $expected) — excluded from timing"
      json_row "$name" "$lang" "wrong_output" "$actual" "$expected"; fail=1; continue
    fi
    [[ "${BENCH_CHECK:-0}" == 1 ]] && { echo "    $lang: ok"; ok_pairs+=("$lang=$bin"); continue; }
    # wasm runs under wasmtime, whose host RSS dwarfs the module's linear memory,
    # so a peak-RSS number isn't comparable to the native ones — skip it (0 => —).
    case "$lang" in
      *-wasm) rss=0 ;;
      *)      rss=$(peak_rss "$bin") ;;
    esac
    json_row "$name" "$lang" "ok" "$actual" "$expected" "$rss" "$peak"
    if (( rss > 0 )); then echo "    $lang: ok  (rss $(( rss / 1024 )) KiB)"; else echo "    $lang: ok  (wasm; mem n/a)"; fi
    hf_args+=(-n "$lang" "$bin")
    ok_pairs+=("$lang=$bin")
  done

  if (( ${#hf_args} > 0 )); then
    if [[ "${BENCH_QUIET:-0}" == 1 ]]; then wait_quiet || exit 1; ticks=$(cpu_ticks); fi
    # --input feeds MODE0 to every timed run: the constant seed keeps the
    # measurement reproducible (and matches the oracle above).
    hyperfine -N --input "$MODE0" --warmup "$WARMUP" "${RUNS_FLAG[@]}" \
      --export-json "$HFDIR/$name.json" $hf_args >/dev/null 2>&1 \
      || { echo "    (hyperfine failed for $name)"; fail=1; }
    [[ "${BENCH_QUIET:-0}" == 1 ]] && { now=$(cpu_since "$ticks"); print -r -- "${now#* }" >> "$STOLEN_LOG"; }
  fi

  # Randomized demo pass: prove each case also runs on unpredictable input. Feeds
  # MODE1 (cryptographically-secure seed) — outputs vary run-to-run, so this is
  # never oracle-checked or charted, just shown. Opt-in: BENCH_RANDOM=1.
  if [[ -n "${BENCH_RANDOM:-}" && ${#ok_pairs} -gt 0 ]]; then
    echo "    [random] same workload, cryptographically-secure seed:"
    for pair in $ok_pairs; do
      rl=${pair%%=*}; rb=${pair#*=}
      echo "      $rl: $("$rb" <"$MODE1" 2>/dev/null) / $("$rb" <"$MODE1" 2>/dev/null) (constant=$expected)"
    done
  fi
done

if [[ "${BENCH_CHECK:-0}" == 1 ]]; then
  echo "\n==> checked ${#CASES} programs, timed none"
  exit $fail
fi
echo "\n==> rendering report"
(( fail == 0 )) || { echo "benchmark failed — published results left untouched" >&2; exit 1; }
# hf/ is untracked and outlives the results.json it was merged into, and
# report.py lays every export in it over results.json. Clear the previous run's
# exports so this run publishes only what it measured and a newer results.json
# (another machine, a merged branch) survives an Osprey-only run.
rm -rf "$OUT/hf"
python3 "$BENCHDIR/merge_results.py" "$OUT" "$RUNOUT" $LANGS \
  || { echo "result merge failed — published results left untouched" >&2; exit 1; }
mkdir -p "$OUT"
if [[ -s "$QUIET_LOG" ]]; then
  export BENCH_NOTE="Before each program was timed, other work used at most $(sort -n "$QUIET_LOG" | tail -1)% of the CPU. Other virtual machines took at most $(sort -n "$STOLEN_LOG" | tail -1)% while it ran."
fi
python3 "$BENCHDIR/report.py" "$OUT" || { echo "report failed" >&2; exit 1; }
rm -rf "$TMP"
echo "==> done."
exit $fail
