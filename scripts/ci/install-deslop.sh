#!/usr/bin/env bash
# Install the `deslop` duplication-gate CLI at the release this repo gates on.
#
# Local / devcontainer installer for the gate binary, matching the CI duplication gate.
# Downloads the release tarball,
# verifies its SHA-256, and installs `deslop` and `deslop-mcp` (the MCP server
# agents use for find-similar) onto PATH.
#
# Usage:
#   scripts/ci/install-deslop.sh [INSTALL_DIR]
#
# INSTALL_DIR defaults to /usr/local/bin when writable, else ~/.local/bin.
# When run in CI ($GITHUB_PATH set) the chosen dir is appended to $GITHUB_PATH
# so subsequent workflow steps (e.g. `make lint`) can find the binary.
set -euo pipefail

RED='\033[0;31m'; GREEN='\033[0;32m'; CYAN='\033[0;36m'; BOLD='\033[1m'; RESET='\033[0m'
say()  { echo -e "${CYAN}${BOLD}▶ $*${RESET}"; }
ok()   { echo -e "${GREEN}✓ $*${RESET}"; }
fail() { echo -e "${RED}✗ $*${RESET}" >&2; exit 1; }

# Pinned: 0.39.0 added an Osprey grammar that returns no parse tree for this repo's own sources
# (src/toolchain/benchmarks/cases/binarytrees/binarytrees.ospml among them) and fails the whole analysis. Move this
# forward once a release parses them.
DESLOP_VERSION="0.41.0"
BASE_URL="https://github.com/Nimblesite/Deslop/releases/download/v${DESLOP_VERSION}"

case "$(uname -s)" in
    Linux)  os=linux ;;
    Darwin) os=macos ;;
    MINGW*|MSYS*|CYGWIN*) os=windows ;;
    *) fail "Unsupported OS for deslop install: $(uname -s) — install manually: $BASE_URL" ;;
esac
case "$(uname -m)" in
    arm64|aarch64) arch=arm64 ;;
    x86_64|amd64)  arch=x64 ;;
    *) fail "Unsupported arch for deslop install: $(uname -m) — install manually: $BASE_URL" ;;
esac

stem="deslop-${DESLOP_VERSION}-${os}-${arch}"
# Windows releases are a zip of .exe tools; the others a tarball of bare ones.
if [[ "$os" == windows ]]; then asset="${stem}.zip"; exe=.exe; else asset="${stem}.tar.gz"; exe=""; fi

# Pick an install dir on PATH (explicit arg wins; else writable system bin; else user bin).
dest="${1:-}"
if [[ -z "$dest" ]]; then
    if [[ -w /usr/local/bin ]]; then dest=/usr/local/bin; else dest="$HOME/.local/bin"; fi
fi
if [[ -n "${GITHUB_PATH:-}" ]]; then
    echo "$dest" >> "$GITHUB_PATH"
fi
if [[ -x "$dest/deslop$exe" && -x "$dest/deslop-mcp$exe" && "$("$dest/deslop$exe" --version)" == "deslop $DESLOP_VERSION" ]]; then
    ok "deslop $DESLOP_VERSION already installed ($dest/deslop)"
    exit 0
fi
mkdir -p "$dest"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

say "Downloading $asset"
curl -sSfL --retry 7 --retry-max-time 180 -o "$tmp/$asset" "$BASE_URL/$asset"
curl -sSfL --retry 7 --retry-max-time 180 -o "$tmp/$asset.sha256" "$BASE_URL/$asset.sha256"

say "Verifying SHA-256"
expected="$(awk '{print $1}' "$tmp/$asset.sha256")"
if command -v sha256sum &>/dev/null; then
    actual="$(sha256sum "$tmp/$asset" | awk '{print $1}')"
else
    actual="$(shasum -a 256 "$tmp/$asset" | awk '{print $1}')"
fi
[[ "$expected" == "$actual" ]] || fail "SHA-256 mismatch: expected $expected, got $actual"
ok "checksum verified"

if [[ "$os" == windows ]]; then unzip -q "$tmp/$asset" -d "$tmp"; else tar -xzf "$tmp/$asset" -C "$tmp"; fi
for tool in deslop deslop-mcp; do
    # The archive holds each tool in its versioned folder or at its top.
    found="$(find "$tmp" -type f -name "$tool$exe" | head -n 1)"
    [[ -n "$found" ]] || fail "$asset holds no $tool$exe"
    install -m 0755 "$found" "$dest/$tool$exe"
    ok "installed $tool ${DESLOP_VERSION} → $dest/$tool"
done

# Local: nudge if the dir isn't already on PATH.
case ":$PATH:" in
    *":$dest:"*) ;;
    *) echo -e "${CYAN}  Note: add $dest to your PATH to run 'deslop' directly.${RESET}" ;;
esac
