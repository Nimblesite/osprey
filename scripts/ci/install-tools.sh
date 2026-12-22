#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Installs the named tool sets on Ubuntu. The Linux CI jobs and the dev container
# image (.devcontainer/Dockerfile) both install through here, so a tool or version is stated once.
# Usage: scripts/ci/install-tools.sh all | <set>...
#   shell     zsh, which the harness scripts run under
#   compiler  clang/LLVM, OpenSSL, SQLite and zsh: links emitted IR and runs the corpus
#   wasm      wasm-ld, wabt, jq and the WASI sysroot
#   proof     clang-21, LLVM 21 and mlir-21-tools for the emitted-IR proofs
#   lldb      lldb-dap 21 for the debugger end-to-end tests
#   display   Xvfb and jq for the VS Code suite
#   website   pandoc and jq
#   ferroui   the system libraries FerroUI links
#   valgrind  cachegrind for the instruction-count gate
#   profiler  glibc's debug symbols
#   lean      elan with the pinned Lean toolchain
#   wasmtime, llvm-cov, osv-scanner   the pinned release binaries
# OSPREY_APT_CACHE names a folder that keeps the downloaded packages for actions/cache.
# OSPREY_APT_FLAGS adds apt-get install options.
set -euo pipefail
cd "$(dirname "$0")/../.."

WASI_SDK_VERSION=25
WASMTIME_VERSION=27.0.0
OSV_SCANNER_VERSION=2.6.0
LLVM_VERSION=21
WASI_SYSROOT=/opt/wasi-sdk/share/wasi-sysroot
SETS=(shell compiler wasm proof lldb display website ferroui valgrind profiler lean wasmtime llvm-cov osv-scanner)
APT_LISTS_READ=/var/lib/apt/lists/osprey-updated

fetch() { curl -fsSL --retry 3 --retry-max-time 60 -o "$1" "$2"; }
# Later steps of a CI job read these; the image sets the same values with ENV.
export_env() { [ -z "${GITHUB_ENV:-}" ] || echo "$1=$2" >> "$GITHUB_ENV"; }
export_path() { [ -z "${GITHUB_PATH:-}" ] || echo "$1" >> "$GITHUB_PATH"; }
by_arch() {
  case "$(uname -m)" in
    x86_64) echo "$1" ;;
    aarch64) echo "$2" ;;
    *) echo "install-tools: unsupported architecture $(uname -m)" >&2; return 1 ;;
  esac
}

apt_update() { bash scripts/ci/apt-update.sh && sudo touch "$APT_LISTS_READ"; }

apt_install() {
  local options=() flags=()
  if [ -n "${OSPREY_APT_CACHE:-}" ]; then
    mkdir -p "$OSPREY_APT_CACHE/partial"
    options=(-o Dir::Cache::Archives="$OSPREY_APT_CACHE" -o APT::Keep-Downloaded-Packages=true)
  fi
  read -ra flags <<< "${OSPREY_APT_FLAGS:-}"
  [ -e "$APT_LISTS_READ" ] || apt_update
  [ -n "${OSPREY_APT_CACHE:-}" ] || bash scripts/ci/apt-prefetch.sh "${flags[@]}" "$@"
  sudo apt-get "${options[@]}" -o Acquire::Retries=3 install -y "${flags[@]}" "$@"
  # The cache action runs as the runner user; apt leaves the packages owned by root.
  [ -z "${OSPREY_APT_CACHE:-}" ] || sudo chown -R "$(id -u):$(id -g)" "$OSPREY_APT_CACHE"
}

# apt.llvm.org's 21 channel is a frozen release branch. The channel of an LLVM still in development
# is a trunk nightly, one of whose lldb-dap builds deadlocked every debug session.
add_llvm_channel() {
  local list=/etc/apt/sources.list.d/llvm-$LLVM_VERSION.list
  [ ! -e "$list" ] || return 0
  . /etc/os-release
  curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key | sudo tee /etc/apt/trusted.gpg.d/apt.llvm.org.asc >/dev/null
  echo "deb https://apt.llvm.org/$VERSION_CODENAME/ llvm-toolchain-$VERSION_CODENAME-$LLVM_VERSION main" | sudo tee "$list" >/dev/null
  sudo rm -f "$APT_LISTS_READ"
}

packages() {
  case "$1" in
    shell) echo zsh ;;
    compiler) echo clang llvm libssl-dev libsqlite3-dev pkg-config zsh wget gnupg ;;
    wasm) echo lld wabt jq ;;
    proof) echo "clang-$LLVM_VERSION" "mlir-$LLVM_VERSION-tools" "llvm-$LLVM_VERSION" ;;
    lldb) echo "lldb-$LLVM_VERSION" ;;
    display) echo xvfb jq ;;
    website) echo pandoc jq ;;
    ferroui) echo libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libx11-dev libx11-xcb-dev \
      libxcb1-dev libfontconfig-dev libfreetype-dev libasound2-dev libzstd-dev ;;
    valgrind) echo valgrind ;;
    profiler) echo libc6-dbg ;;
    lean | wasmtime | llvm-cov | osv-scanner) ;;
    *) echo "install-tools: unknown tool set $1" >&2; return 1 ;;
  esac
}

finish_wasm() {
  if [ ! -d "$WASI_SYSROOT/lib/wasm32-wasip1" ]; then
    fetch /tmp/wasi-sysroot.tar.gz \
      "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-$WASI_SDK_VERSION/wasi-sysroot-$WASI_SDK_VERSION.0.tar.gz"
    sudo mkdir -p "$WASI_SYSROOT"
    # The tarball unpacks to a versioned folder; strip it for a stable path.
    sudo tar -xzf /tmp/wasi-sysroot.tar.gz -C "$WASI_SYSROOT" --strip-components=1
    rm -f /tmp/wasi-sysroot.tar.gz
  fi
  test -d "$WASI_SYSROOT/lib/wasm32-wasip1"
  export_env OSPREY_WASI_SYSROOT "$WASI_SYSROOT"
  wasm-ld --version
}

finish_proof() {
  export_env OSPREY_PROOF_CLANG "clang-$LLVM_VERSION"
  export_env MLIR_BIN "/usr/lib/llvm-$LLVM_VERSION/bin"
  "clang-$LLVM_VERSION" --version
}

finish_lldb() {
  # The distro's lldb 18 to 20 report wrong source paths over DAP, ignore breakpoint conditions or flake on
  # x86_64, so there is no fallback. Named by version: "the newest lldb-dap on the box" once let another toolchain take this path.
  local dap=/usr/lib/llvm-$LLVM_VERSION/bin/lldb-dap
  test -x "$dap"
  sudo ln -sf "$dap" /usr/bin/lldb-dap
  lldb-dap --version | head -2
  # Ubuntu's debuginfod profile script makes lldb-dap ask the network for every module's symbols,
  # which took `launch` past the suite's 45 s bound (actions/runner-images#14545).
  sudo rm -f /etc/profile.d/debuginfod.sh /etc/profile.d/debuginfod.csh
  export_env DEBUGINFOD_URLS ""
}

finish_lean() {
  curl -sSfL https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh \
    | sh -s -- -y --default-toolchain "$(cat src/toolchain/benchmarks/proof/tools/lean-toolchain)"
  export_path "$HOME/.elan/bin"
}

finish_wasmtime() {
  local archive=/tmp/wasmtime.tar.xz sha
  sha=$(by_arch 74678f6ec49d8b858ca5181d5492b967245f6c072b5763ea14a75eee1ad3c2d7 b4b5a47d4856e508a20d6ba6aeb32444fdaaa13771f1794b19e7f56fa6ef8d3a)
  fetch "$archive" "https://github.com/bytecodealliance/wasmtime/releases/download/v$WASMTIME_VERSION/wasmtime-v$WASMTIME_VERSION-$(uname -m)-linux.tar.xz"
  echo "$sha  $archive" | sha256sum --check
  sudo mkdir -p /opt/wasmtime
  sudo tar -xJf "$archive" -C /opt/wasmtime --strip-components=1
  rm -f "$archive"
  export_path /opt/wasmtime
}

finish_llvm-cov() { bash scripts/ci/install-cargo-llvm-cov.sh; }

finish_osv-scanner() {
  local binary=/tmp/osv-scanner sha
  sha=$(by_arch ca69b3d3cd08f889a49dc0a383122f71cc528b83803671df5fd874d97485b108 2c71403eb443d05891c4f268c3ad771cf4f16e5443463fd7851ef8f454d3c7e4)
  fetch "$binary" "https://github.com/google/osv-scanner/releases/download/v$OSV_SCANNER_VERSION/osv-scanner_linux_$(by_arch amd64 arm64)"
  echo "$sha  $binary" | sha256sum --check
  sudo install -m 0755 "$binary" /usr/local/bin/osv-scanner
  rm -f "$binary"
}

[ "$#" -gt 0 ] || { echo "install-tools: name at least one tool set" >&2; exit 1; }
[ "$*" != all ] || set -- "${SETS[@]}"
wanted=()
for tool in "$@"; do
  names=$(packages "$tool")
  read -ra names <<< "$names"
  wanted+=("${names[@]}")
  case "$tool" in proof | lldb) add_llvm_channel ;; esac
done
[ "${#wanted[@]}" -eq 0 ] || apt_install "${wanted[@]}"
for tool in "$@"; do
  if declare -F "finish_$tool" >/dev/null; then "finish_$tool"; fi
done
