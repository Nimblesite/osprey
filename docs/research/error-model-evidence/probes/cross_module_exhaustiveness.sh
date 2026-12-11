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
