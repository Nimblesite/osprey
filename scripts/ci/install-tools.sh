#!/usr/bin/env bash
# [CI-LINUX-TOOLS] Installs the named tool sets on Ubuntu. The Linux CI jobs and the dev container
# image (.devcontainer/Dockerfile) both install through here, so a tool or version is stated once.
# Usage: scripts/ci/install-tools.sh all | <set>...
#   shell     zsh, which the harness scripts run under
#   compiler  clang/LLVM, OpenSSL, SQLite and zsh: links emitted IR and runs the corpus; clang-21 for the C runtime
#   wasm      wasm-ld, wabt, jq and the WASI sysroot
#   proof     clang-21, LLVM 21 and mlir-21-tools for the emitted-IR proofs
#   lldb      lldb-dap 21 for the debugger end-to-end tests
#   display   Xvfb and jq for the VS Code suite
#   website   pandoc and jq
#   deezl     jq, SymPy, Graphviz, python-chess and RDKit, which work out the right answers for five Deezl languages
#   ferroui   the system libraries FerroUI links
#   valgrind  cachegrind for the instruction-count gate
#   profiler  glibc's debug symbols
#   daw       ffmpeg and xxd, which Perception's renderer test calls
#   lean      elan with the pinned Lean toolchain
#   wasmtime, llvm-cov, osv-scanner   the pinned release binaries
#   released-osprey   the last release of Osprey, which runs the checks of the repository's own rules [CI-REPO-RULES]
# and what only the split repositories' CI needs, since all of them share the image [CI-LINUX-SHARED-IMAGE]:
#   registry  PostgreSQL 16, PgBouncer, HAProxy, LLVM 18 and .NET (osprey-packages)
#   terraform the registry's infrastructure check (osprey-packages)
#   native    wasm-opt, z3, a JDK and sdkmanager (osprey-native; the Android SDK's licence keeps it out of the image)
#   uv        the pinned linters (osprey-examples, perception)
# OSPREY_APT_CACHE names a folder that keeps the downloaded packages for actions/cache.
# OSPREY_APT_FLAGS adds apt-get install options.
set -euo pipefail
cd "$(dirname "$0")/../.."

WASI_SDK_VERSION=25
WASI_SYSROOT_SHA256=d09c62c18efcddffe4b2fdd8c5830109cc8e36130cdbc9acdc0bd1b204c942bb
WASMTIME_VERSION=27.0.0
OSV_SCANNER_VERSION=2.7.1
RELEASED_OSPREY_VERSION=0.51.2
TERRAFORM_VERSION=1.5.7
UV_VERSION=0.11.3
LLVM_VERSION=21
WASI_SYSROOT=/opt/wasi-sdk/share/wasi-sysroot
SETS=(shell compiler wasm proof lldb display website deezl ferroui valgrind profiler daw lean wasmtime llvm-cov osv-scanner released-osprey registry terraform native uv)
APT_LISTS_READ=/var/lib/apt/lists/osprey-updated

fetch() { bash scripts/ci/fetch.sh "$1" "$2"; }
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
  APT_ARCHIVES="${OSPREY_APT_CACHE:-}" bash scripts/ci/apt-prefetch.sh "${options[@]}" "${flags[@]}" "$@"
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
  fetch /tmp/llvm.asc https://apt.llvm.org/llvm-snapshot.gpg.key
  sudo install -m 0644 /tmp/llvm.asc /etc/apt/trusted.gpg.d/apt.llvm.org.asc
  echo "deb https://apt.llvm.org/$VERSION_CODENAME/ llvm-toolchain-$VERSION_CODENAME-$LLVM_VERSION main" | sudo tee "$list" >/dev/null
  sudo rm -f "$APT_LISTS_READ"
}

# Ubuntu 26.04 carries PostgreSQL 18 only; the registry runs on 16.
add_postgres_channel() {
  local list=/etc/apt/sources.list.d/pgdg.list key=/etc/apt/trusted.gpg.d/apt.postgresql.org.asc
  [ ! -e "$list" ] || return 0
  . /etc/os-release
  fetch /tmp/postgresql.asc https://www.postgresql.org/media/keys/ACCC4CF8.asc
  sudo install -m 0644 /tmp/postgresql.asc "$key"
  echo "deb [signed-by=$key] https://apt.postgresql.org/pub/repos/apt $VERSION_CODENAME-pgdg main" | sudo tee "$list" >/dev/null
  sudo rm -f "$APT_LISTS_READ"
}

packages() {
  case "$1" in
    shell) echo zsh ;;
    compiler) echo "clang-$LLVM_VERSION" "llvm-$LLVM_VERSION" "libclang-rt-$LLVM_VERSION-dev" clang llvm libssl-dev libsqlite3-dev pkg-config zsh wget gnupg ;;
    wasm) echo lld wabt jq ;;
    proof) echo "clang-$LLVM_VERSION" "libclang-rt-$LLVM_VERSION-dev" "mlir-$LLVM_VERSION-tools" "llvm-$LLVM_VERSION" ;;
    lldb) echo "lldb-$LLVM_VERSION" ;;
    display) echo xvfb jq ;;
    website) echo pandoc jq ;;
    deezl) echo jq python3-sympy graphviz abcmidi python3-pip ;;
    ferroui) echo libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libx11-dev libx11-xcb-dev \
      libxcb1-dev libfontconfig-dev libfreetype-dev libasound2-dev libzstd-dev ;;
    valgrind) echo valgrind ;;
    profiler) echo libc6-dbg ;;
    daw) echo ffmpeg xxd ;;
    registry) echo postgresql-16 pgbouncer haproxy shellcheck llvm-18 llvm-18-tools mlir-18-tools dotnet-sdk-10.0 zlib1g-dev libdigest-sha-perl xxd libpq-dev ;;
    native) echo binaryen z3 openjdk-25-jdk-headless sdkmanager ;;
    lean) echo zstd ;;
    wasmtime | llvm-cov | osv-scanner | released-osprey | terraform | uv) ;;
    *) echo "install-tools: unknown tool set $1" >&2; return 1 ;;
  esac
}

finish_wasm() {
  if [ ! -d "$WASI_SYSROOT/lib/wasm32-wasip1" ]; then
    fetch /tmp/wasi-sysroot.tar.gz \
      "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-$WASI_SDK_VERSION/wasi-sysroot-$WASI_SDK_VERSION.0.tar.gz"
    echo "$WASI_SYSROOT_SHA256  /tmp/wasi-sysroot.tar.gz" | sha256sum --check
    sudo mkdir -p "$WASI_SYSROOT"
    # The tarball unpacks to a versioned folder; strip it for a stable path.
    sudo tar -xzf /tmp/wasi-sysroot.tar.gz -C "$WASI_SYSROOT" --strip-components=1
    rm -f /tmp/wasi-sysroot.tar.gz
  fi
  test -d "$WASI_SYSROOT/lib/wasm32-wasip1"
  export_env OSPREY_WASI_SYSROOT "$WASI_SYSROOT"
  wasm-ld --version
}

# [RUNTIME-RELEASE-COMPILER] The C runtime is built with the clang that its proofs read, never with the runner's GCC.
finish_compiler() {
  export_env OSPREY_RUNTIME_CC "clang-$LLVM_VERSION"
  "clang-$LLVM_VERSION" --version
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
  fetch /tmp/elan-init.sh https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh
  sh /tmp/elan-init.sh -y --default-toolchain "$(cat src/toolchain/benchmarks/proof/tools/lean-toolchain)"
  export_path "$HOME/.elan/bin"
  # elan fetches a toolchain on its first use: use it here, not in the first proof. Lean's server sometimes answers
  # with an error page for a moment.
  local try
  for try in 1 2 3 4 5; do
    "$HOME/.elan/bin/lean" --version && return 0
    sleep $((try * 5))
  done
  return 1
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
  sha=$(by_arch fb7dab19a8bd9bbe5c3189f09d4b7ee1820c9553a23bac202648a56efd2f6ee8 983d22fbad9724514e3fcc6acc83b5fa64c5ffa6b0d9f510028f22c1b223ff81)
  fetch "$binary" "https://github.com/google/osv-scanner/releases/download/v$OSV_SCANNER_VERSION/osv-scanner_linux_$(by_arch amd64 arm64)"
  echo "$sha  $binary" | sha256sum --check
  sudo install -m 0755 "$binary" /usr/local/bin/osv-scanner
  rm -f "$binary"
}

finish_released-osprey() {
  local archive=/tmp/osprey.tar.gz folder=/opt/osprey-release
  # No release is built for Linux on arm64, where the dev container builds the compiler itself.
  if [ "$(uname -m)" != x86_64 ]; then echo "install-tools: no Osprey release for $(uname -m)"; return 0; fi
  fetch "$archive" "https://github.com/Nimblesite/osprey/releases/download/v$RELEASED_OSPREY_VERSION/osprey-$RELEASED_OSPREY_VERSION-linux-x64.tar.gz"
  echo "f3219d8115cd94eda5b01cd39731a626d0b4f7060ad6ce4d460d9277ae059bc0  $archive" | sha256sum --check
  sudo mkdir -p "$folder"
  sudo tar -xzf "$archive" -C "$folder"
  sudo ln -sfn "$(find "$folder" -name osprey -type f -perm -u+x | head -1)" /usr/local/bin/osprey-release
  rm -f "$archive"
}

# The JDK's folder names the architecture, which one JAVA_HOME for every image cannot.
finish_native() { sudo ln -sfn "/usr/lib/jvm/java-25-openjdk-$(by_arch amd64 arm64)" /usr/lib/jvm/current; }

finish_terraform() {
  local archive=/tmp/terraform.zip arch sha
  arch=$(by_arch amd64 arm64)
  sha=$(by_arch c0ed7bc32ee52ae255af9982c8c88a7a4c610485cf1d55feeb037eab75fa082c f4b4ad7c6b6088960a667e34495cae490fb072947a9ff266bf5929f5333565e4)
  fetch "$archive" "https://releases.hashicorp.com/terraform/$TERRAFORM_VERSION/terraform_${TERRAFORM_VERSION}_linux_$arch.zip"
  echo "$sha  $archive" | sha256sum --check
  sudo unzip -qo "$archive" terraform -d /usr/local/bin
  rm -f "$archive"
}

finish_deezl() {
  # Ubuntu has no package of python-chess, Qiskit or Beancount 3, and an old one of RDKit. RDKit needs numpy and Pillow, and Qiskit and Beancount
  # all that follows them. The hashes are for Python 3.12 to 3.14, on x86-64 and ARM.
  # pip cannot remove Ubuntu's own numpy, so the pinned one goes beside it, in the folder Python reads first.
  local folder=/tmp/deezl-wheels
  mkdir -p "$folder"
  cat > "$folder/requirements.txt" <<'PINS'
chess==2.1.0 --hash=sha256:fbdb9b008e15525d47fd7fbdcd36c78df562899b80a4978439a7c29dc1b0ef39
rdkit==2026.9.3 --hash=sha256:1c983ae349d85e1947df9dd66a4406177f9a8515bf0f0752f94b39857e910020 --hash=sha256:12543fa43e5aba0188e6bce9275cc9230cc93894fc161de6c50f5d7f31260a8d --hash=sha256:da6635735c00cb015f373cbdeedc6e7075163d0555823db37948f1d347267c53 --hash=sha256:8105e6b304c3efe1828524efa299d1c6b6c7e9ab62e968e796008224c96a3295 --hash=sha256:1e29c17542f074dd5f932c0911da2f8c8f3086ab58ddcbfe669d9c4828107075 --hash=sha256:0fa1fa53ed1f9e7e52a4cdac315efee370baa7c924b6421aebcfbe92f57f5656
numpy==2.5.5 --hash=sha256:704d819265e5d1064d932968e9ee85fff2103ccc78c05b878c06943ba27b8507 --hash=sha256:824025655df929268bfe6b47ed91a00d14209a6f760847cf150be446829e1ce4 --hash=sha256:c48960d420e90cf305cb1fde0d4e6082cc90512cda87a9acf0b6e04e91cf4abe --hash=sha256:a0750f2156d53446caca85663d0b65d67214e1664b9050454a731ea1418d176a --hash=sha256:ae2b8285d0b4eed24739c3ca9ec0fa424a0247489c01e1d5fe2815a599e11d33 --hash=sha256:cc6eb7502facce90349b4097a26821af224aaa0ab36e78304711cdb544352882
pillow==13.0.0 --hash=sha256:42d63be3af4f9b951b199b0a9d23365d37ab14687e6d77b74940432c8515c4ca --hash=sha256:5f56499c1a74d2b862beb0c33b8016f99d095858455df9d21583bbbc1c15b582 --hash=sha256:e91c2b1cbeae768c98752e67e717e283d68dae45717b41f2d91eaee648e37b7d --hash=sha256:8bf295fe459343bc6093c8e5e0df60bfa189e0fcb775a22e2c2488fdeccc6c0d --hash=sha256:19b66ca0a4d25cc0200b381ce824c7ea090db61427315e73cfb05dbf1b35c369 --hash=sha256:5933fcea5a5ba64c686f55c886a115cbfd92f2900460784a1e79909fdbafd7b6
qiskit==2.6.3 --hash=sha256:f7eb5f642918c9e0c71a637f468d5df66e6b4a442e500d8bf70f50606c9e9b81 --hash=sha256:f5fd2814215bd1395e36dfd8183faf5eec83ebd56606415075a95d85e6018cf3
scipy==1.18.1 --hash=sha256:f55fa87b6c612ecd6b058f167c53231b1d14e412efe361d3d6e38b3631c73218 --hash=sha256:fdaf5ea890a6183d0565f51a61799d67081bd5b1cf03c5f4b3fd3732108625c9 --hash=sha256:ac0333bdf38309aa3dcbe7e3fa7ea29e7a2c37c6ea306a757b700ded8e4596ad --hash=sha256:3c085faa2cfa879c5141df483f836f4d691045a078224a670fa570fa01612d89 --hash=sha256:d416b16cccfd70fbf62400e84d0bb2f4e6af519a45557f1692c749b37f14b315 --hash=sha256:2d3ab0e8c69a17dd3559eab8cbb88f258e285c94d572c2719033f90f83290c89
rustworkx==0.18.1 --hash=sha256:1ebd2441a51c68a784df8c62dc2e6f1a9f58c0eb1c2e21fd59776e08f55c0c0b --hash=sha256:c42a0a52463ff78c0dd03426efa7b40b17b433689c2a5ab6aaaf14173c2a9e31
dill==0.4.1 --hash=sha256:1e1ce33e978ae97fcfcff5638477032b801c46c7c65cf717f95fbc2248f79a9d
stevedore==5.10.0 --hash=sha256:47c48dc09e75933106c1bba0a7690eef3b5acecdb807df6d47cc40b2532fa927
typing_extensions==4.16.0 --hash=sha256:481caa481374e813c1b176ada14e97f1f67a4539ce9cfeb3f350d78d6370c2e8
beancount==3.2.3 --hash=sha256:60a8febabd2e128c51ca1f8cdb4f86b02fd83fa20cfe9ecd74be5b1a32c3d40b --hash=sha256:1c85e85ff4c3f7b180bf3b51e0829889eeab7e893b27cde6ed28ee55f340a46c --hash=sha256:856a00d8f6cdfa0fdb33811efad0dc997df4101eba1de5415bc2bdc0f9a0aa59 --hash=sha256:89e66a583b8d6d5e5e23246eb0b0d2049fff9bcbaa40cc2569ac88e90bc8c95c --hash=sha256:f3035e4d81fef388bd51d28862a067e70f2c810745deadb1a1409623f30459ed --hash=sha256:1764843d42ff294bb3cd435bc7bfc1802d36976bb5a68ccbe9cdad36f415d88b
click==8.5.1 --hash=sha256:8bb5376d2006950386f8c6427613334a2acadc5f559cb80e638d00b4df957e37
python-dateutil==4.0.0 --hash=sha256:a5e246f79eb80475e691bf93862cead98decd8a498cf53ba0516fcdc0f50dc1c
regex==2026.12.25 --hash=sha256:caf8167b290f5e0c6f23739a119ca06a3044874d15fd663212574f996f7db0c7 --hash=sha256:88c41ebb270e3ecda19432fdc3a28d166308501184e3cc8ce1f20331eaf0d4f4 --hash=sha256:1891bd0c3f1cd78b49bfc2b62efd5d6c0885db2d683c998d9ebf826a4a1e0670 --hash=sha256:97eafcfd12b24e0d7a359d7ffa818b196e4640e01c6d9368881c06883072a2dc --hash=sha256:528cde676e276389b94c6897eebe1bae02ff4e7a67d8e84d805bd1043eb89b6d --hash=sha256:c5162086ed50e8e09bc8d2f12f1ce49028947768d34e4c2f1b1c5975f91d6732
PINS
  sudo python3 -m pip install --break-system-packages --ignore-installed --no-deps --only-binary :all: --require-hashes -r "$folder/requirements.txt"
}

finish_uv() {
  local archive=/tmp/uv.tar.gz sha
  sha=$(by_arch c0f3236f146e55472663cfbcc9be3042a9f1092275bbe3fe2a56a6cbfd3da5ce 711382e3158433f06b11d99afb440f4416359fc3c84558886d8ed8826a921bff)
  fetch "$archive" "https://github.com/astral-sh/uv/releases/download/$UV_VERSION/uv-$(uname -m)-unknown-linux-gnu.tar.gz"
  echo "$sha  $archive" | sha256sum --check
  sudo tar -xzf "$archive" -C /usr/local/bin --strip-components=1
  rm -f "$archive"
  uv python install 3.12
}

[ "$#" -gt 0 ] || { echo "install-tools: name at least one tool set" >&2; exit 1; }
[ "$*" != all ] || set -- "${SETS[@]}"
wanted=()
for tool in "$@"; do
  names=$(packages "$tool")
  read -ra names <<< "$names"
  wanted+=("${names[@]}")
  case "$tool" in proof | lldb) add_llvm_channel ;; registry) add_postgres_channel ;; esac
done
[ "${#wanted[@]}" -eq 0 ] || apt_install "${wanted[@]}"
for tool in "$@"; do
  if declare -F "finish_$tool" >/dev/null; then "finish_$tool"; fi
done
