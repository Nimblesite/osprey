#!/usr/bin/env bash
# Deslop-style CI overfitting gate runner for Overwatch ([OVERWATCH-CI-GATE]).
# Runs identically inside GitHub Actions (`.github/actions/overwatch` / `action.yml`)
# and locally (`make _overwatch`).
#
# In PR `diff-only` mode, resolves each modified file's nearest subproject root
# (`Cargo.toml`, `osprey.toml`, `package.json`, `pyproject.toml`, `go.mod`) so
# large monorepos finish in seconds even on a cold cache while indexing 100% of
# each touched crate/package's tests and merging SARIF 2.1.0 + JSON + Step Summary.
set -euo pipefail

ROOT="${OVERWATCH_PATH:-.}"
FAIL_ON="${OVERWATCH_FAIL_ON:-suspect}"
FAIL_OVER="${OVERWATCH_FAIL_OVER:-0}"
MODE="${OVERWATCH_MODE:-both}"
DIFF_ONLY="${OVERWATCH_DIFF_ONLY:-auto}"
BASE_REF="${OVERWATCH_BASE_REF:-}"
PROVIDER="${OVERWATCH_PROVIDER:-local}"
MODEL="${OVERWATCH_MODEL:-local-hash-v1}"
EMBED_URL="${OVERWATCH_EMBED_URL:-}"
API_KEY_ENV="${OVERWATCH_API_KEY_ENV:-}"
THRESHOLD="${OVERWATCH_THRESHOLD:-}"
REVIEW="${OVERWATCH_REVIEW:-}"
JUDGE="${OVERWATCH_JUDGE:-off}"
CONFIG="${OVERWATCH_CONFIG:-}"
SARIF_FILE="${OVERWATCH_SARIF_FILE:-target/overwatch.sarif}"
JSON_FILE="${OVERWATCH_JSON_FILE:-target/overwatch.json}"
ANNOTATIONS="${OVERWATCH_ANNOTATIONS:-true}"
JOB_SUMMARY="${OVERWATCH_JOB_SUMMARY:-true}"

resolve_bin() {
  if [[ -n "${OVERWATCH_BIN:-}" && -x "${OVERWATCH_BIN}" ]]; then
    printf '%s\n' "${OVERWATCH_BIN}"
    return 0
  fi
  for cand in "./target/overwatch" "target/overwatch" "$(command -v overwatch 2>/dev/null || true)"; do
    if [[ -n "$cand" && -x "$cand" ]]; then
      printf '%s\n' "$cand"
      return 0
    fi
  done
  echo "overwatch CI gate error: could not locate compiled overwatch binary (set OVERWATCH_BIN or build target/overwatch)" >&2
  return 2
}

BIN="$(resolve_bin)"
mkdir -p "$(dirname "$SARIF_FILE")" "$(dirname "$JSON_FILE")"

USE_DIFF="false"
if [[ "$DIFF_ONLY" == "true" ]]; then
  USE_DIFF="true"
elif [[ "$DIFF_ONLY" == "auto" && "${GITHUB_EVENT_NAME:-}" == "pull_request" ]]; then
  USE_DIFF="true"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

write_empty_outputs() {
  printf '{"root":"%s","findings":[],"stats":{"filesScanned":0,"filesReparsed":0,"codeUnits":0,"testUnits":0}}\n' "$ROOT" > "$JSON_FILE"
  printf '{"$schema":"https://json.schemastore.org/sarif-2.1.0.json","version":"2.1.0","runs":[{"tool":{"driver":{"name":"Overwatch","version":"0.1.0","rules":[]}},"results":[]}]}\n' > "$SARIF_FILE"
  if [[ "$JOB_SUMMARY" == "true" && -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '## Overwatch Overfitting Gate — PASS — No modified source files in diff\n\nNo source files changed in this pull request.\n' >> "$GITHUB_STEP_SUMMARY"
  fi
  if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
    {
      echo "findings=0"
      echo "blocking=0"
      echo "passed=true"
      echo "files-reparsed=0"
      echo "json-file=$JSON_FILE"
      echo "sarif-file=$SARIF_FILE"
    } >> "$GITHUB_OUTPUT"
  fi
}

run_single_scan() {
  local scan_root="$1"
  local only_file="$2"
  local out_json="$3"
  local out_sarif="$4"
  local out_summary="$5"
  local args=(
    scan "$scan_root"
    --mode "$MODE"
    --provider "$PROVIDER"
    --model "$MODEL"
    --judge "$JUDGE"
    --fail-on "$FAIL_ON"
    --fail-over "$FAIL_OVER"
    --json "$out_json"
    --sarif "$out_sarif"
    --summary "$out_summary"
  )
  if [[ -n "$CONFIG" ]]; then args+=(--config "$CONFIG"); fi
  if [[ -n "$EMBED_URL" ]]; then args+=(--embedding-url "$EMBED_URL"); fi
  if [[ -n "$API_KEY_ENV" ]]; then args+=(--api-key-env "$API_KEY_ENV"); fi
  if [[ -n "$THRESHOLD" ]]; then args+=(--threshold "$THRESHOLD"); fi
  if [[ -n "$REVIEW" ]]; then args+=(--review "$REVIEW"); fi
  if [[ "$ANNOTATIONS" == "true" ]]; then args+=(--gha-annotations); fi
  if [[ -n "$only_file" ]]; then args+=(--only-files "$only_file"); fi
  "$BIN" "${args[@]}"
}

# Full-workspace mode (push / workflow_dispatch / diff-only=false)
if [[ "$USE_DIFF" != "true" ]]; then
  SUMMARY_TMP="$TMP_DIR/summary.md"
  set +e
  run_single_scan "$ROOT" "" "$JSON_FILE" "$SARIF_FILE" "$SUMMARY_TMP"
  EXIT_CODE=$?
  set -e
  if [[ "$JOB_SUMMARY" == "true" && -n "${GITHUB_STEP_SUMMARY:-}" && -f "$SUMMARY_TMP" ]]; then
    cat "$SUMMARY_TMP" >> "$GITHUB_STEP_SUMMARY"
  fi
  if [[ -f "$JSON_FILE" && -n "${GITHUB_OUTPUT:-}" ]]; then
    python3 - "$JSON_FILE" "$FAIL_ON" "$EXIT_CODE" "$JSON_FILE" "$SARIF_FILE" <<'PY' >> "$GITHUB_OUTPUT"
import json, sys
jpath, fail_on, exit_code, out_json, out_sarif = sys.argv[1:6]
data = json.load(open(jpath, encoding="utf-8"))
findings = data.get("findings", [])
ranks = {"Overfitted": 0, "Suspect": 1, "NeedsReview": 2}
limit = {"overfitted": 0, "suspect": 1, "review": 2}.get(fail_on, -1)
blocking = sum(1 for f in findings if f.get("verdict", {}).get("kind") != "Legitimate" and limit >= 0 and ranks.get(f.get("severity", ""), 9) <= limit)
reparsed = data.get("stats", {}).get("filesReparsed", 0)
print(f"findings={len(findings)}")
print(f"blocking={blocking}")
print(f"passed={'true' if exit_code == '0' else 'false'}")
print(f"files-reparsed={reparsed}")
print(f"json-file={out_json}")
print(f"sarif-file={out_sarif}")
PY
  fi
  exit "$EXIT_CODE"
fi

# PR diff-only mode: resolve changed files & group by containing subproject root
# (single-project repos resolve directly to $ROOT; monorepos scan only touched crates/packages).
BASE="${BASE_REF:-${GITHUB_BASE_REF:+origin/${GITHUB_BASE_REF}}}"
if [[ -z "$BASE" ]]; then
  echo "overwatch CI gate: diff-only requested without base ref; falling back to full scan of ${ROOT}" >&2
  SUMMARY_TMP="$TMP_DIR/summary.md"
  set +e
  run_single_scan "$ROOT" "" "$JSON_FILE" "$SARIF_FILE" "$SUMMARY_TMP"
  EXIT_CODE=$?
  set -e
  if [[ "$JOB_SUMMARY" == "true" && -n "${GITHUB_STEP_SUMMARY:-}" && -f "$SUMMARY_TMP" ]]; then
    cat "$SUMMARY_TMP" >> "$GITHUB_STEP_SUMMARY"
  fi
  exit "$EXIT_CODE"
fi

CHANGED_LIST="$TMP_DIR/changed_files.txt"
git -C "$ROOT" diff --name-only --diff-filter=ACMR "$BASE" HEAD -- > "$CHANGED_LIST"
if [[ ! -s "$CHANGED_LIST" ]]; then
  echo "Overwatch CI gate: no modified source files in diff against ${BASE}; passing cleanly."
  write_empty_outputs
  exit 0
fi

# Partition changed source files into subproject buckets (manifest-aware).
PLAN_JSON="$TMP_DIR/plan.json"
python3 - "$ROOT" "$CHANGED_LIST" "$PLAN_JSON" <<'PY'
import json, os, sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
changed_lines = [l.strip() for l in open(sys.argv[2], encoding="utf-8") if l.strip()]
SRC_EXTS = {".osp", ".ospml", ".rs", ".dart", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".go", ".c", ".h", ".cpp", ".cc", ".cxx", ".hpp", ".cs", ".fs", ".fsx", ".php", ".java", ".swift", ".kt", ".kts"}
MANIFESTS = ("Cargo.toml", "osprey.toml", "package.json", "pyproject.toml", "go.mod")
SKIP_MANIFEST_DIRS = {"tests", "test", "ui", "vscode", "scripts", "examples"}

buckets: dict[str, list[str]] = {}
for rel in changed_lines:
    p = (root / rel).resolve()
    if not p.is_file() or p.suffix.lower() not in SRC_EXTS:
        continue
    try:
        p.relative_to(root)
    except ValueError:
        continue
    # Walk upward from file parent to find nearest leaf package/crate root strictly inside `root`.
    # Skip umbrella directories that themselves contain nested subproject trees (e.g. `src/pyproject.toml`
    # when `src/osprey` or `src/toolchain` live underneath) so a PR never duplicate-scans the entire monorepo.
    def is_umbrella(d: Path) -> bool:
        return (d / "osprey").is_dir() or (d / "toolchain").is_dir() or (d / "crates").is_dir() or (d / "packages").is_dir()

    chosen = root
    cur = p.parent
    while cur != root and cur.parent != cur:
        if cur.name.lower() not in SKIP_MANIFEST_DIRS and not is_umbrella(cur):
            if any((cur / m).is_file() for m in MANIFESTS):
                chosen = cur
                break
        cur = cur.parent
    if chosen == root and is_umbrella(root / "src"):
        # Monorepo root file outside any subproject (e.g. scripts/ci/* or src/osprey/tests/*):
        # scope to the narrowest non-umbrella directory subtree.
        rel_parts = p.relative_to(root).parts
        cand = root / Path(*rel_parts[:2]) if len(rel_parts) >= 3 else p.parent
        if is_umbrella(cand) and len(rel_parts) >= 4:
            cand = root / Path(*rel_parts[:3])
        chosen = cand
    key = "." if chosen == root else chosen.relative_to(root).as_posix()
    rel_in_scope = p.relative_to(chosen).as_posix()
    buckets.setdefault(key, []).append(rel_in_scope)

plan = [{"scope": k, "files": sorted(set(v))} for k, v in sorted(buckets.items())]
json.dump(plan, open(sys.argv[3], "w", encoding="utf-8"))
PY

NUM_SCOPES="$(python3 -c 'import json,sys; print(len(json.load(open(sys.argv[1]))))' "$PLAN_JSON")"
if [[ "$NUM_SCOPES" == "0" ]]; then
  echo "Overwatch CI gate: no supported source files changed in diff against ${BASE}; passing cleanly."
  write_empty_outputs
  exit 0
fi

# Run Overwatch once per touched subproject scope (1 scope for single-project repos) and merge outputs!
python3 - "$ROOT" "$PLAN_JSON" "$TMP_DIR" "$BIN" "$MODE" "$PROVIDER" "$MODEL" "$JUDGE" "$FAIL_ON" "$FAIL_OVER" "$JSON_FILE" "$SARIF_FILE" "$ANNOTATIONS" "$CONFIG" "$EMBED_URL" "$API_KEY_ENV" "$THRESHOLD" "$REVIEW" <<'PY'
import json, os, subprocess, sys
from pathlib import Path

(
    root_s, plan_s, tmp_s, ow_bin, mode, provider, model, judge,
    fail_on, fail_over_s, out_json_s, out_sarif_s, annotations,
    config, embed_url, api_key_env, threshold, review,
) = sys.argv[1:19]

root = Path(root_s)
tmp = Path(tmp_s)
plan = json.load(open(plan_s, encoding="utf-8"))
fail_over = int(fail_over_s)

merged_findings = []
merged_sarif_results = []
sarif_rules = []
totals = {
    "filesScanned": 0, "filesReparsed": 0, "codeUnits": 0, "testUnits": 0,
    "added": 0, "updated": 0, "evicted": 0, "unchanged": 0,
    "salsaRevision": 0, "salsaEarlyCutoffs": 0, "salsaMemoHits": 0,
    "freshJudgeCalls": 0, "cachedJudgeCalls": 0,
}

for idx, entry in enumerate(plan):
    scope_rel = entry["scope"]
    scan_root = root if scope_rel == "." else (root / scope_rel)
    only_list = tmp / f"only_{idx}.txt"
    only_list.write_text("\n".join(entry["files"]) + "\n", encoding="utf-8")
    j_part = tmp / f"part_{idx}.json"
    s_part = tmp / f"part_{idx}.sarif"
    args = [
        ow_bin, "scan", str(scan_root),
        "--mode", mode,
        "--provider", provider,
        "--model", model,
        "--judge", judge,
        "--fail-on", "none",
        "--only-files", str(only_list),
        "--json", str(j_part),
        "--sarif", str(s_part),
    ]
    if config:
        args += ["--config", config]
    if embed_url:
        args += ["--embedding-url", embed_url]
    if api_key_env:
        args += ["--api-key-env", api_key_env]
    if threshold:
        args += ["--threshold", threshold]
    if review:
        args += ["--review", review]
    if annotations == "true":
        args += ["--gha-annotations"]
    proc = subprocess.run(args, capture_output=True, text=True)
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr or proc.stdout)
        sys.exit(proc.returncode)
    # Prefix annotation file paths when scanning a monorepo subproject so GitHub maps them to repo root!
    for line in proc.stdout.splitlines():
        if line.startswith(("::error ", "::warning ")) and scope_rel != ".":
            line = line.replace("file=", f"file={scope_rel}/", 1)
        print(line)
    part = json.load(open(j_part, encoding="utf-8"))
    st = part.get("stats", {})
    for k in totals:
        totals[k] = max(totals[k], st.get(k, 0)) if k == "salsaRevision" else totals[k] + st.get(k, 0)
    for f in part.get("findings", []):
        if scope_rel != ".":
            f["code"]["path"] = f"{scope_rel}/{f['code']['path']}"
            for n in f.get("neighbors", []):
                n["testPath"] = f"{scope_rel}/{n['testPath']}"
        merged_findings.append(f)
    sp = json.load(open(s_part, encoding="utf-8"))
    run0 = sp.get("runs", [{}])[0]
    if not sarif_rules:
        sarif_rules = run0.get("tool", {}).get("driver", {}).get("rules", [])
    for r in run0.get("results", []):
        if scope_rel != ".":
            for loc in r.get("locations", []):
                art = loc.get("physicalLocation", {}).get("artifactLocation", {})
                if "uri" in art:
                    art["uri"] = f"{scope_rel}/{art['uri']}"
            for rl in r.get("relatedLocations", []):
                art = rl.get("physicalLocation", {}).get("artifactLocation", {})
                if "uri" in art:
                    art["uri"] = f"{scope_rel}/{art['uri']}"
        merged_sarif_results.append(r)

ranks = {"Overfitted": 0, "Suspect": 1, "NeedsReview": 2}
limit = {"overfitted": 0, "suspect": 1, "review": 2}.get(fail_on, -1)
blocking = sum(1 for f in merged_findings if f.get("verdict", {}).get("kind") != "Legitimate" and limit >= 0 and ranks.get(f.get("severity", ""), 9) <= limit)
exit_code = 1 if (limit >= 0 and blocking > fail_over) else 0

merged_report = {
    "root": str(root),
    "analysisMode": mode,
    "embeddingProvider": provider,
    "embeddingModel": model,
    "stats": totals,
    "findings": merged_findings,
}
json.dump(merged_report, open(out_json_s, "w", encoding="utf-8"))

merged_sarif = {
    "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
    "version": "2.1.0",
    "runs": [{
        "tool": {"driver": {
            "name": "Overwatch",
            "informationUri": "https://github.com/Nimblesite/osprey",
            "version": "0.1.0",
            "rules": sarif_rules,
        }},
        "results": merged_sarif_results,
    }],
}
json.dump(merged_sarif, open(out_sarif_s, "w", encoding="utf-8"))

summary_path = os.environ.get("GITHUB_STEP_SUMMARY", "")
if os.environ.get("OVERWATCH_JOB_SUMMARY", "true") == "true" and summary_path:
    badge = (
        "PASS — No blocking placeholders left over"
        if exit_code == 0
        else f"FAIL — {blocking} blocking placeholder finding(s) (ceiling: {fail_over}, gate: `{fail_on}`)"
    )
    scopes_str = ", ".join("`" + e["scope"] + "`" for e in plan)
    lines = [
        f"## Overwatch Overfitting Gate — {badge}",
        "",
        "| Metric | Value |",
        "| --- | --- |",
        f"| Scopes scanned | {scopes_str} |",
        f"| Functions checked | {totals['codeUnits']} code vs. {totals['testUnits']} tests (test-only partition) |",
        f"| Files scanned / AST re-parsed | {totals['filesScanned']} scanned · {totals['filesReparsed']} AST re-parsed (Salsa rev {totals['salsaRevision']}, {totals['salsaMemoHits']} memo hits, {totals['salsaEarlyCutoffs']} early cutoffs) |",
        f"| Findings / Blocking | {len(merged_findings)} total · {blocking} blocking (`--fail-on {fail_on} --fail-over {fail_over}`) |",
        "",
    ]
    if merged_findings:
        lines += [
            "### Flagged Functions",
            "",
            "| Verdict | Location | Closest Test | Judge | Score |",
            "| --- | --- | --- | --- | ---: |",
        ]
        for f in merged_findings:
            best = f["neighbors"][0] if f.get("neighbors") else None
            best_s = f"`{best['testPath']}:{best['testStartLine']}` (`{best['testSymbol']}`)" if best else "-"
            judge_kind = f.get("verdict", {}).get("kind", "Unjudged")
            lines.append(f"| **{f['severity']}** | `{f['code']['path']}:{f['code']['startLine']}` (`{f['code']['symbol']}`) | {best_s} | {judge_kind} | {f['topScore']:.3f} |")
    else:
        lines.append("No placeholders or test-shaped shortcuts detected.")
    with open(summary_path, "a", encoding="utf-8") as sf:
        sf.write("\n".join(lines) + "\n")

gh_out = os.environ.get("GITHUB_OUTPUT", "")
if gh_out:
    with open(gh_out, "a", encoding="utf-8") as of:
        of.write(f"findings={len(merged_findings)}\n")
        of.write(f"blocking={blocking}\n")
        of.write(f"passed={'true' if exit_code == 0 else 'false'}\n")
        of.write(f"files-reparsed={totals['filesReparsed']}\n")
        of.write(f"json-file={out_json_s}\n")
        of.write(f"sarif-file={out_sarif_s}\n")

sys.exit(exit_code)
PY
