# [PROOF-TRUST] Replay one Lean export with the three Osprey kernels, or with
# the PROOF_BACKENDS subset a CI row was given so the rows split one slow gate.
# The calling proof target has built the checkers and set root and out.
replay() {
  local file=$1 theorem=$2 axioms=$3 directory=${4:-$out} backend result
  for backend in ${PROOF_BACKENDS:-gc arc wasm}; do
    if [[ $backend == wasm ]]; then
      result=$(printf '%s\t%s\n' "$file" "$theorem" | node "$root/scripts/proof/proof-batch-wasm.mjs" "$root/target/proof/openai/check-batch.wasm" "$directory")
    else
      result=$(printf '%s\t%s\n' "$directory/$file" "$theorem" | "$root/target/proof/openai/check-batch.$backend")
    fi
    echo "$backend $result"
    local prefix="PASS $theorem | axioms: "
    [[ $result == "$prefix"* ]] || return 1
    local actual=${result#"$prefix"}
    [[ $(axiom_names "$actual") == "$(axiom_names "$axioms")" ]] || return 1
  done
}

# take_part PART: a slow gate checks its proofs, refuses its broken compilers, or does both. The two can run beside each other,
# so the broken ones have a folder of their own.
take_part() {
  part=$1
  case "$part" in
    all|proofs) ;;
    mutants) out="$out-mutants" ;;
    *) echo "unknown proof part: $part" >&2; exit 2 ;;
  esac
}

_replay_batch_backend() {
  local backend=$1 file=$2 directory=$3 csv=$4 out_file=$5
  if [[ $backend == wasm ]]; then
    printf 'batch\t%s\t%s\n' "$file" "$csv" | node --stack-size=4096 "$root/scripts/proof/proof-batch-wasm.mjs" "$root/target/proof/openai/check-batch.wasm" "$directory" > "$out_file"
  else
    printf 'batch\t%s\t%s\n' "$directory/$file" "$csv" | "$root/target/proof/openai/check-batch.$backend" > "$out_file"
  fi
}

_verify_batch_output() {
  local backend=$1 out_file=$2 line i=0 spec theorem axioms prefix actual
  shift 2
  local specs=("$@")
  while IFS= read -r line; do
    echo "$backend $line"
    (( i < ${#specs[@]} )) || return 1
    spec=${specs[$i]}
    theorem=${spec%%=*}
    axioms=${spec#*=}
    prefix="PASS $theorem | axioms: "
    [[ $line == "$prefix"* ]] || return 1
    actual=${line#"$prefix"}
    [[ $(axiom_names "$actual") == "$(axiom_names "$axioms")" ]] || return 1
    i=$((i + 1))
  done < "$out_file"
  (( i == ${#specs[@]} ))
}

# Replay every theorem from one batched export across all backends in parallel.
# Each entry after `<file> <directory>` has the form `<theorem>=<axioms>`.
replay_batch() {
  local file=$1 directory=$2 csv="" spec backend pids=() out_files=() i=0
  shift 2
  for spec in "$@"; do csv+="${csv:+,}${spec%%=*}"; done
  for backend in ${PROOF_BACKENDS:-gc arc wasm}; do
    local out_file="$directory/${file}.${backend}.out"
    out_files+=("$out_file")
    _replay_batch_backend "$backend" "$file" "$directory" "$csv" "$out_file" &
    pids+=($!)
  done
  # Every result is collected before anything else starts: checking the answers forks, and once the shell gets the
  # number of an ended job for a new process, bash forgets how that job ended ("not a child of this shell").
  local pid ended=0
  for pid in "${pids[@]}"; do wait "$pid" || ended=1; done
  (( ended == 0 )) || return 1
  for backend in ${PROOF_BACKENDS:-gc arc wasm}; do
    _verify_batch_output "$backend" "${out_files[$i]}" "$@" || return 1
    i=$((i + 1))
  done
}

# Export one Lean module's named theorems in a single lean4export call and
# replay them as one batch across every backend in parallel.
# Usage: export_and_replay_batch <dir> <module> <stem> <theorem=axioms>...
export_and_replay_batch() {
  local dir=$1 module=$2 stem=$3 spec theorems=()
  shift 3
  (( $# > 0 ))
  for spec in "$@"; do theorems+=("${spec%%=*}"); done
  LEAN_PATH="$dir:$lean_path" "$exporter" "$module" -- "${theorems[@]}" > "$dir/$stem.ndjson"
  replay_batch "$stem.ndjson" "$dir" "$@"
}

# Spawn chunked export_and_replay_batch jobs so large theorem sets spread across
# cores without repeating lean4export per theorem or piling all checks on one GC core.
# Usage: spawn_replay_chunks <dir> <module> <stem> <chunk_size> <theorem=axioms>...
spawn_replay_chunks() {
  local dir=$1 module=$2 stem=$3 size=$4 idx=0
  shift 4
  local all=("$@") total=$#
  while (( idx < total )); do
    local chunk=("${all[@]:idx:size}")
    spawn export_and_replay_batch "$dir" "$module" "${stem}_${idx}" "${chunk[@]}"
    idx=$((idx + size))
  done
}

# The certificate's traversal order does not change its axiom dependencies.
axiom_names() {
  printf '%s\n' "$1" | tr ',' '\n' | sed 's/^ //' | LC_ALL=C sort
}

# Lean can report a declaration or application mismatch for a broken proof.
# Require its kernel diagnostic to point inside the intended theorem.
kernel_rejected_at() { rejected_at "$1" "$2" "$3" ': error: [(]kernel[)]'; }

# A mutant counts as rejected only when Lean reports an error matching
# `pattern` (default: any error) on a line inside `theorem` of `source`; an
# error anywhere else (syntax, import, another theorem) is not a rejection.
rejected_at() {
  local source=$1 theorem=$2 log=$3 pattern=${4:-': error'}
  awk -v theorem="$theorem" -v source="$source" -v pattern="$pattern" '
    { sub(/^private /, "") }
    FNR == NR {if ($1 == "theorem" && $2 == theorem) start=FNR
      else if (start && !end && /^(theorem |def |end )/) end=FNR
      next}
    index($0, source ":") == 1 && $0 ~ pattern {
      split(substr($0, length(source) + 2), pos, ":")
      if (start && pos[1]>=start && (!end || pos[1]<end)) rejected=1}
    END {exit !rejected}' "$source" "$log"
}

# Write `source` with `edit` (a sed script) applied to `target`; fail when the
# edit changes nothing, so a stale pattern can never pass as a mutant.
mutate_lean() {
  local source=$1 edit=$2 target=$3
  sed "$edit" "$source" > "$target"
  ! cmp -s "$source" "$target"
}

# Generate the same four compiler corruptions for both ownership validators.
# `grow` derives its result with the consuming append, which frees the source:
# a leak keeps the source (a plain append), a double free frees it again after
# the append, and an early free frees it before the append reads it. A `managed-`
# fault is the same one in the `grow` whose elements are managed.
grow_mutation() {
  local element=i64
  if [[ $1 == managed-* ]]; then element='i8*'; fi
  awk -v fault="${1#managed-}" -v element="$element" '
    /^define / {body = /@grow\$mono[0-9]+\(/ && index($0, "(i8* %$p0, " element " %$p1)")}
    /^define / {conditional = /@growWhen\$mono[0-9]+\(/}
    conditional && fault == "stale-phi" && / = phi i8\*/ {changed += sub(/\[ %r[0-9]+,/, "[ %$p0,")}
    /^declare i8\* @osprey_list_append_of\(/ {declared = 1}
    fault == "leak" && !declared && /^declare i8\* @osprey_list_append_take\(/ {print "declare i8* @osprey_list_append_of(i8*, i64, i32)"; declared = 1}
    body && fault != "stale-phi" && / = call i8\* @osprey_list_append_take\(i8\* %\$p0,/ {
      changed++
      if (fault == "leak") {sub(/_take\(/, "_of("); print; next}
      if (fault == "early-free") print "  call void @osp_ownership_free(i8* %$p0)"
      print
      if (fault == "double-free") print "  call void @osp_ownership_free(i8* %$p0)"
      next
    }
    {print}
    END {exit changed != 1}
  ' "$2" > "$3"
}

# Theorems export and replay independently, so a gate runs them as bounded
# background jobs: `spawn cmd args...` starts one once fewer than PROOF_JOBS
# (default: the CPU count) are running, and `await_all` fails when any did.
proof_pids=()
proof_failed=0
# Block until one background job ends: `wait -n -p` on bash 5.1+ needs no polling sleep.
_wait_one() {
  if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
    local done_pid="" pid kept=()
    wait -n -p done_pid "${proof_pids[@]}" || proof_failed=1
    if [[ -n $done_pid ]]; then
      for pid in ${proof_pids[@]+"${proof_pids[@]}"}; do
        [[ $pid != "$done_pid" ]] && kept+=("$pid")
      done
      proof_pids=(${kept[@]+"${kept[@]}"})
      return
    fi
  else
    sleep 0.05
  fi
  reap_ended
}

spawn() {
  local limit=${PROOF_JOBS:-$(getconf _NPROCESSORS_ONLN)}
  reap_ended
  while (( ${#proof_pids[@]} >= limit )); do
    _wait_one
  done
  "$@" &
  proof_pids+=($!)
}

# Collect every replay that has ended, whichever it is, so one long replay never
# holds the free slots behind it (bash records an ended job's status for `wait`).
reap_ended() {
  local pid kept=()
  for pid in ${proof_pids[@]+"${proof_pids[@]}"}; do
    if kill -0 "$pid" 2> /dev/null; then kept+=("$pid"); else wait "$pid" || proof_failed=1; fi
  done
  proof_pids=(${kept[@]+"${kept[@]}"})
}

await_all() {
  local pid
  for pid in ${proof_pids[@]+"${proof_pids[@]}"}; do wait "$pid" || proof_failed=1; done
  proof_pids=()
  (( proof_failed == 0 ))
}
