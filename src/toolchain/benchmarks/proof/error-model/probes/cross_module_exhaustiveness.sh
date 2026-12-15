#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Reproduce error-case evolution across module boundaries.
set -euo pipefail

project=$(mktemp -d "${TMPDIR:-/tmp}/osprey-error-cases.XXXXXX")
trap 'rm -rf "$project"' EXIT
mkdir "$project/src"
compiler=${OSPREY_BIN:-osprey}

write_provider() {
  cat > "$project/src/provider.osp" <<EOF_PROVIDER
namespace catalog {
    module Provider {
        export type LoadError = NotFound { reason: string } | Parse { reason: string }$1
        export fn sample() -> LoadError = $2 { reason: "diagnostic" }
        export fn fetch() -> Result<int, LoadError> = Error { message: $2 { reason: "diagnostic" } }
    }
}
EOF_PROVIDER
}

write_consumer() {
  local entry=$1
  local extra_arm=${2:-}
  if [[ $entry == *.py ]]; then
    cat > "$project/src/$entry" <<EOF_PYTHON
# osprey: flavor=python
from catalog import Provider

def describe(error: Provider.LoadError) -> str:
    match error:
        case Provider.NotFound():
            return "not found"
        case Provider.Parse():
            return "parse"
$extra_arm

def main() -> None:
    print(describe(Provider.sample()))
EOF_PYTHON
  elif [[ $entry == *.ospml ]]; then
    cat > "$project/src/$entry" <<EOF_ML
import catalog::Provider

describe (error: Provider::LoadError) = match error
    Provider::NotFound _ => "not found"
    Provider::Parse _ => "parse"
$extra_arm

main () = print (describe (Provider::sample ()))
EOF_ML
  else
    cat > "$project/src/$entry" <<EOF_DEFAULT
import catalog::Provider

fn describe(error: Provider::LoadError) -> string = match error {
    Provider::NotFound { _ } => "not found"
    Provider::Parse { _ } => "parse"
$extra_arm
}

fn main() = print(describe(Provider::sample()))
EOF_DEFAULT
  fi
}

expect_output() {
  local expected=$1
  local output
  output=$("$compiler" "$project" --run)
  if [[ $output != "$expected" ]]; then
    printf 'Expected %s, got %s\n' "$expected" "$output" >&2
    return 1
  fi
}

expect_diagnostic() {
  local expected=$1
  local output
  if output=$("$compiler" "$project" --check 2>&1); then
    printf 'Expected rejection containing %s\n' "$expected" >&2
    return 1
  fi
  if [[ $output != *"$expected"* ]]; then
    printf 'Expected diagnostic containing %s, got:\n%s\n' "$expected" "$output" >&2
    return 1
  fi
}

# An arm that catches a failure without naming it warns, then runs [ERR-MATCH].
expect_swallowed() {
  local expected=$1
  local output
  output=$("$compiler" "$project" --check 2>&1)
  if [[ $output != *"can catch \`$expected"*"(implicit-failure"* ]]; then
    printf 'Expected an implicit-failure warning naming %s, got:\n%s\n' "$expected" "$output" >&2
    return 1
  fi
  if "$compiler" "$project" --check --warnings-as-errors >/dev/null 2>&1; then
    printf 'Expected --warnings-as-errors to refuse %s\n' "$expected" >&2
    return 1
  fi
  expect_output swallowed
}

for entry in main.osp main.ospml main.py; do
  cat > "$project/osprey.toml" <<EOF_MANIFEST
[project]
name = "error_case_evolution"
entry = "src/$entry"
source_roots = ["src"]
EOF_MANIFEST

  write_provider "" Parse
  if [[ $entry == *.py ]]; then
    write_consumer "$entry" $'        case _:\n            return "something else"'
  else
    write_consumer "$entry" '    _ => "something else"'
  fi
  expect_output parse

  write_provider ' | Timeout { reason: string }' Timeout
  expect_output "something else"

  write_provider "" Parse
  write_consumer "$entry"
  expect_output parse
  write_provider ' | Timeout { reason: string }' Timeout
  expect_diagnostic "has no arm for catalog::Provider::Timeout"

  if [[ $entry == *.py ]]; then
    write_consumer "$entry" $'        case Provider.Timeout():\n            return "timeout"'
  elif [[ $entry == *.ospml ]]; then
    write_consumer "$entry" '    Provider::Timeout _ => "timeout"'
  else
    write_consumer "$entry" '    Provider::Timeout { _ } => "timeout"'
  fi
  expect_output timeout
  printf '%s PASS: old match rejected, old wildcard swallowed Timeout, named Timeout ran\n' "$entry"

  # [ERR-MATCH] & [ERR-MODEL-GAPS-PATTERN] Result<int, LoadError> checks.
  write_result_consumer() {
    local arms=$1
    if [[ $entry == *.py ]]; then
      cat > "$project/src/$entry" <<EOF_PY_RES
# osprey: flavor=python
from catalog import Provider

def forwardResult(res: Result[int, Provider.LoadError]) -> Result[int, Provider.LoadError]:
    match res:
        case whole:
            return whole

def describeResult(res: Result[int, Provider.LoadError]) -> str:
    match res:
        case Success(value=v):
            return toString(v)
$arms

def main() -> None:
    print(describeResult(forwardResult(Provider.fetch())))
EOF_PY_RES
    elif [[ $entry == *.ospml ]]; then
      cat > "$project/src/$entry" <<EOF_ML_RES
import catalog::Provider

forwardResult (res: Result<int, Provider::LoadError>) = match res
    whole => whole

describeResult (res: Result<int, Provider::LoadError>) = match res
    Success value => toString value
$arms

main () = print (describeResult (forwardResult (Provider::fetch ())))
EOF_ML_RES
    else
      cat > "$project/src/$entry" <<EOF_DEF_RES
import catalog::Provider

fn forwardResult(res: Result<int, Provider::LoadError>) -> Result<int, Provider::LoadError> =
    match res { whole => whole }

fn describeResult(res: Result<int, Provider::LoadError>) -> string = match res {
    Success { value } => toString(value)
$arms
}

fn main() = print(describeResult(forwardResult(Provider::fetch())))
EOF_DEF_RES
    fi
  }

  write_provider ' | Timeout { reason: string }' Timeout
  if [[ $entry == *.py ]]; then
    write_result_consumer $'        case Error:\n            return "failed"'
    expect_output failed
    write_result_consumer $'        case _:\n            return "swallowed"'
    expect_swallowed "Error { message: _ }"
    write_result_consumer $'        case Error(message=Provider.NotFound()):\n            return "not found"\n        case Error:\n            return "swallowed"'
    expect_swallowed "Error { message: catalog::Provider::Parse"
    write_result_consumer $'        case Error(message=Provider.NotFound()):\n            return "not found"\n        case Error(message=Provider.Parse()):\n            return "parse"'
    expect_diagnostic "Error { message: catalog::Provider::Timeout"
    write_result_consumer $'        case Error(message=Provider.NotFound()):\n            return "not found"\n        case Error(message=Provider.Parse()):\n            return "parse"\n        case Error(message=Provider.Timeout()):\n            return "timeout"'
  elif [[ $entry == *.ospml ]]; then
    write_result_consumer '    Error _ => "failed"'
    expect_output failed
    write_result_consumer '    _ => "swallowed"'
    expect_swallowed "Error { message: _ }"
    write_result_consumer $'    Error(message = Provider::NotFound _) => "not found"\n    Error _ => "swallowed"'
    expect_swallowed "Error { message: catalog::Provider::Parse"
    write_result_consumer $'    Error(message = Provider::NotFound _) => "not found"\n    Error(message = Provider::Parse _) => "parse"'
    expect_diagnostic "Error { message: catalog::Provider::Timeout"
    write_result_consumer $'    Error(message = Provider::NotFound _) => "not found"\n    Error(message = Provider::Parse _) => "parse"\n    Error(message = Provider::Timeout _) => "timeout"'
  else
    write_result_consumer '    Error { message: _ } => "failed"'
    expect_output failed
    write_result_consumer '    _ => "swallowed"'
    expect_swallowed "Error { message: _ }"
    write_result_consumer $'    Error { message: Provider::NotFound { _ } } => "not found"\n    Error { message: _ } => "swallowed"'
    expect_swallowed "Error { message: catalog::Provider::Parse"
    write_result_consumer $'    Error { message: Provider::NotFound { _ } } => "not found"\n    Error { message: Provider::Parse { _ } } => "parse"'
    expect_diagnostic "Error { message: catalog::Provider::Timeout"
    write_result_consumer $'    Error { message: Provider::NotFound { _ } } => "not found"\n    Error { message: Provider::Parse { _ } } => "parse"\n    Error { message: Provider::Timeout { _ } } => "timeout"'
  fi
  expect_output timeout
  printf '%s PASS [ERR-MATCH]: whole Error accepted, outer/nested catch-all warns and runs, Timeout named\n' "$entry"
  unlink "$project/src/$entry"
done

# TypeScript 0.39.2 loses the module qualification of a switch case.
unlink "$project/src/provider.osp"
cat > "$project/osprey.toml" <<'EOF_MANIFEST'
[project]
name = "error_case_evolution"
entry = "src/main.ts"
source_roots = ["src"]
typescript_sources = ["src/provider.ts"]
EOF_MANIFEST
write_ts_provider() {
  cat > "$project/src/provider.ts" <<EOF_PROVIDER
// osprey: namespace=catalog
// osprey: module=Provider
export type LoadError = { kind: "notFound" } | { kind: "parse" }$1;
export function sample(): LoadError { return { kind: "$2" }; }
export function fetch(): Result<int, LoadError> { return Error({ kind: "$2" }); }
EOF_PROVIDER
}

write_ts_consumer() {
  cat > "$project/src/main.ts" <<EOF_TYPESCRIPT
// osprey: namespace=catalog
import { LoadError, sample$1 } from "./provider";

function describe(error: LoadError): string {
  switch (error.kind) {
    case "notFound": return "not found";
    case "parse": return "parse";
${2:-}
  }
}

function main() { print(describe(sample())); }
EOF_TYPESCRIPT
}

write_ts_provider "" parse
write_ts_consumer ""
expect_diagnostic 'unknown variant in match expression: variant `NotFound` is not defined in type `catalog::Provider::LoadError`'

# A named import exposes each constructor for the switch lowering to link.
write_ts_consumer ", NotFound, Parse"
expect_output parse
write_ts_provider ' | { kind: "timeout" }' timeout
expect_diagnostic "has no arm for catalog::Provider::Timeout"

write_ts_consumer ", NotFound, Parse" '    default: return "something else";'
expect_diagnostic 'List every `kind` with its own `case`.'
write_ts_consumer ", NotFound, Parse, Timeout" '    case "timeout": return "timeout";'
expect_output timeout
printf 'main.ts PASS: explicit case imports work, old match and default rejected, named Timeout ran\n'

# [ERR-MATCH] TypeScript Result<int, LoadError> checks (`case "error":` -> `Error { message: _ }`).
write_ts_result_consumer() {
  cat > "$project/src/main.ts" <<EOF_TS_RES
// osprey: namespace=catalog
import { LoadError, fetch$1 } from "./provider";

function describe(error: LoadError): string {
  switch (error.kind) {
    case "notFound": return "not found";
    case "parse": return "parse";
$3
  }
}

function describeResult(res: Result<int, LoadError>): string {
  switch (res.kind) {
    case "success": return toString(res.value);
$2
  }
}

function forwardResult(res: Result<int, LoadError>): Result<int, LoadError> { return res; }

function main() { print(describeResult(forwardResult(fetch()))); }
EOF_TS_RES
}

write_ts_provider ' | { kind: "timeout" }' timeout
write_ts_result_consumer ", NotFound, Parse, Timeout" '    case "error": return "failed";' '    case "timeout": return "timeout";'
expect_output failed
write_ts_result_consumer ", NotFound, Parse, Timeout" '    default: return "swallowed";' '    case "timeout": return "timeout";'
expect_diagnostic 'List every `kind` with its own `case`.'
write_ts_result_consumer ", NotFound, Parse" '    case "error": return describe(res.error);' ''
expect_diagnostic "has no arm for catalog::Provider::Timeout"
write_ts_result_consumer ", NotFound, Parse, Timeout" '    case "error": return describe(res.error);' '    case "timeout": return "timeout";'
expect_output timeout

nested_failure=$(cat <<'EOF_NESTED'
    case "error": {
      const error = res.error;
      switch (error.kind) {
        case "notFound": print("not found"); break;
        case "parse": print("parse"); break;
        PAYLOAD_CASE
      }
      return "checked";
    }
EOF_NESTED
)
named_timeout='case "timeout": print("timeout"); break;'
catch_all='default: print("swallowed"); break;'
write_ts_result_consumer ", NotFound, Parse, Timeout" "${nested_failure/PAYLOAD_CASE/$named_timeout}" '    case "timeout": return "timeout";'
expect_output $'timeout\nchecked'
write_ts_result_consumer ", NotFound, Parse, Timeout" "${nested_failure/PAYLOAD_CASE/$catch_all}" '    case "timeout": return "timeout";'
expect_diagnostic 'List every `kind` with its own `case`.'
printf 'main.ts PASS [ERR-MATCH]: case "error" accepted, default rejected, nested Timeout named\n'
