#!/usr/bin/env bash
# [AST-COMPARE] Regenerates docs/designs/ast-comparison/*.td from each language's real
# compiler and verifies each against that compiler parsing real code. Fails on any
# mismatch. Needs python3, node, dotnet (SDK in csharp/global.json), rustc and cargo.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$ROOT/scripts/ast-compare
OUT=$ROOT/docs/designs/ast-comparison
WORK=$ROOT/target/ast-compare
TS_VERSION=6.0.3
# dotnet/dotnet commit whose Roslyn sources are the C# corpus.
CSHARP_CORPUS=ef337b7203340687128c518691b3971cdd5447d1
mkdir -p "$WORK"

python3 -I "$HERE/python_ast.py" "$OUT/python.td" 2> "$WORK/python.log"

npm install --silent --no-save --prefix "$WORK/ts" "typescript@$TS_VERSION"
node "$HERE/typescript_ast.mjs" "$WORK/ts" "$OUT/typescript.td"

csharp() {
  local sdk dll commit corpus=$WORK/csharp-corpus
  sdk=$(node -p 'require(process.argv[1]).sdk.version' "$HERE/csharp/global.json")
  dll=$(dotnet --list-sdks | awk -v v="$sdk" '$1 == v { gsub(/[][]/, "", $2); print $2 }')/$sdk/Roslyn/bincore/Microsoft.CodeAnalysis.CSharp.dll
  commit=$(LC_ALL=C grep -aoE '\+[0-9a-f]{40}' "$dll" | head -1 | tr -d +)
  curl -fsSL -o "$WORK/Syntax.xml" "https://raw.githubusercontent.com/dotnet/dotnet/$commit/src/roslyn/src/Compilers/CSharp/Portable/Syntax/Syntax.xml"
  if [ ! -d "$corpus/.git" ]; then
    git init -q "$corpus"
    git -C "$corpus" remote add origin https://github.com/dotnet/dotnet.git
    git -C "$corpus" sparse-checkout set src/roslyn/src/Compilers/CSharp/Portable src/roslyn/src/Workspaces/CSharp
    git -C "$corpus" fetch -q --depth 1 --filter=blob:none origin "$CSHARP_CORPUS"
    git -C "$corpus" checkout -q FETCH_HEAD
  fi
  mkdir -p "$corpus/fixture" && cp "$HERE/csharp/fixture/accessors.cs" "$corpus/fixture/"
  (cd "$HERE/csharp" && dotnet run -c Release --artifacts-path "$WORK/dotnet" -- "$WORK/Syntax.xml" "$corpus" "$OUT/csharp.td")
}
csharp

rust() {
  local version crates=$WORK/crates dumps=$WORK/rust-dumps
  version=$(rustc --version | awk '{ print $2 }')
  curl -fsSL -o "$WORK/ast.rs" "https://raw.githubusercontent.com/rust-lang/rust/$version/compiler/rustc_ast/src/ast.rs"
  curl -fsSL -o "$WORK/span_lib.rs" "https://raw.githubusercontent.com/rust-lang/rust/$version/compiler/rustc_span/src/lib.rs"
  mkdir -p "$crates" "$dumps"
  while read -r crate; do
    [ -f "$dumps/$crate.ast" ] && continue
    local name edition
    name=$(sed -E 's/-[0-9]+\.[0-9]+\.[0-9]+.*$//' <<< "$crate")
    if [ ! -d "$crates/$crate" ]; then
      curl -fsSL "https://static.crates.io/crates/$name/$crate.crate" | tar -xz -C "$crates"
    fi
    edition=$(grep -m1 -oE 'edition *= *"[0-9]+"' "$crates/$crate/Cargo.toml" | grep -oE '[0-9]+' || echo 2015)
    RUSTC_BOOTSTRAP=1 nice rustc -Zunpretty=ast-tree --edition "$edition" --crate-type lib "$crates/$crate/src/lib.rs" > "$dumps/$crate.tmp"
    mv "$dumps/$crate.tmp" "$dumps/$crate.ast"
  done < "$HERE/rust/crates.txt"
  RUSTC_VERSION=$version CARGO_TARGET_DIR=$WORK/cargo cargo run -q --release --manifest-path "$HERE/rust/Cargo.toml" -- \
    "$WORK/ast.rs" "$OUT/rust.td" "$WORK/span_lib.rs" -- "$dumps"/*.ast
}
rust

for f in "$OUT"/*.td "$ROOT/src/toolchain/schemas/ast.td"; do
  npx --yes typediagram@0.13.0 --to rust "$f" > /dev/null
  echo "parsed $f"
done
node "$HERE/stats.mjs" "$ROOT/src/toolchain/schemas/ast.td" "$OUT"
