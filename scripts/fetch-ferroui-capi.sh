#!/usr/bin/env bash
# [FERROUI-RAW] Fetches FerroUI's source at the pinned revision (scripts/ferroui-capi-version) into
# $FERROUI_SRC_DIR, for scripts/ferroui-bindings.py, then builds once per revision the universal C ABI
# library (`ferroui-capi`) and caches ONLY the shared library + `ferroui.h` + licence (~20 MB, not a
# 3.5 GB Cargo target). Prints the cached prefix (`<prefix>/lib`, `<prefix>/include/ferroui.h`).
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
rev=${FERROUI_CAPI_REV:-$(tr -d '[:space:]' < "$here/scripts/ferroui-capi-version")}
raw_os=$(uname -s | tr '[:upper:]' '[:lower:]')
arch=$(uname -m)
cache_root=${FERROUI_CAPI_CACHE:-$HOME/.cache/osprey/ferroui-capi}
src=${FERROUI_SRC_DIR:-$HOME/.cache/osprey/ferroui-src}

case "$raw_os" in
    darwin) os=darwin; lib_name="libferroui_capi.dylib" ;;
    linux) os=linux; lib_name="libferroui_capi.so" ;;
    mingw*|msys*|cygwin*) os=windows; lib_name="ferroui_capi.dll" ;;
    *) echo "Unsupported OS for ferroui-capi: $raw_os" >&2; exit 1 ;;
esac

prefix="$cache_root/${rev}-${os}-${arch}"

fix_macos_id() {
    local dylib="$1"
    if [ "$os" = darwin ]; then
        local current
        current=$(otool -D "$dylib" | tail -n 1)
        if [ "$current" != "@rpath/libferroui_capi.dylib" ]; then
            install_name_tool -id @rpath/libferroui_capi.dylib "$dylib"
            codesign --force --sign - "$dylib" >/dev/null 2>&1 || true
        fi
    fi
}

if [ "$(git -C "$src" rev-parse HEAD 2>/dev/null || true)" != "$rev" ]; then
    rm -rf "$src"
    mkdir -p "$src"
    git -C "$src" init --quiet
    git -C "$src" fetch --quiet --depth 1 https://github.com/wieslawsoltes/FerroUI.git "$rev"
    git -C "$src" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
fi

if [ -f "$prefix/lib/$lib_name" ] && [ -f "$prefix/include/ferroui.h" ]; then
    fix_macos_id "$prefix/lib/$lib_name"
    echo "$prefix"
    exit 0
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/ferroui-capi-build.XXXXXX")
cleanup() { rm -rf "$work"; }
trap cleanup EXIT
# ferroui-capi links ProGPU's Rust bindings, which live in that submodule (not its nested ones).
git -C "$src" submodule update --quiet --init --depth 1 third_party/ProGPU

target_dir="${FERROUI_CAPI_TARGET_DIR:-$work/target}"
# Run from inside $src so Cargo never inherits an enclosing Osprey workspace's .cargo/config.toml
# (which sets build.warnings = "deny" and would fail on upstream FerroUI crate warnings).
if [ "$os" = windows ]; then
    # Strip MSYS2 bin dirs and target MSVC so mozangle's bindgen never trips MSVC 14.52 STL1000 (#17).
    clean_path=$(printf '%s' "$PATH" | awk -v RS=: -v ORS=: 'tolower($0) !~ /(^|\/)(ucrt64|mingw64|mingw32)\/bin$/ { print }' | sed 's/:$//')
    (cd "$src" && PATH="$clean_path" \
        BINDGEN_EXTRA_CLANG_ARGS="--target=x86_64-pc-windows-msvc -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH" \
        RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=/IGNORE:4217" \
        CARGO_TARGET_DIR="$target_dir" cargo build --release --locked -p ferroui-capi >&2)
else
    (cd "$src" && CARGO_TARGET_DIR="$target_dir" cargo build --release --locked -p ferroui-capi >&2)
fi

mkdir -p "$prefix/lib" "$prefix/include"
cp "$target_dir/release/$lib_name" "$prefix/lib/$lib_name"
fix_macos_id "$prefix/lib/$lib_name"
if [ -f "$target_dir/release/ferroui_capi.dll.lib" ]; then
    cp "$target_dir/release/ferroui_capi.dll.lib" "$prefix/lib/ferroui_capi.dll.lib"
    cp "$target_dir/release/ferroui_capi.dll.lib" "$prefix/lib/ferroui_capi.lib"
fi
cp "$src/src/FerroUI.CApi/include/ferroui.h" "$prefix/include/ferroui.h"
[ -f "$src/LICENSE" ] && cp "$src/LICENSE" "$prefix/LICENSE"
[ -f "$src/NOTICE-PROJECT.md" ] && cp "$src/NOTICE-PROJECT.md" "$prefix/NOTICE-PROJECT.md"

echo "$prefix"
