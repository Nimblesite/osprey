# osprey: flavor=python
"""[BENCH-RELEASE] Installs every compiler the benchmarks compare, on x86-64 Ubuntu,
for .github/workflows/benchmarks.yml.

The workflow installs Rust and Node.js itself. Each download is pinned to its SHA-256.
Run: target/release/osprey src/toolchain/benchmarks/install-tools.py --run --quiet
"""

CODON_VERSION = "0.20.6"
CODON_SHA = "688772b279465e6d6ad7269741844f17dc5834eef4333f8a7851b6446f7143b6"
DART_VERSION = "3.13.3"
DART_SHA = "549c182cffbdc6864df7509c16fec646c73fe6cb8a18c2cb572db1292f300cd7"
BLOOD_VERSION = "0.0.28"
BLOOD_SHA = "6722f48ec0407017595c0539682077132385607710f1657e3766884a6483365b"
RATTLE_VERSION = "0.1.0-preview.4"
RATTLE_SHA = "28c8ecdd1abdf68c17d87b962b176458b3c00cf6e19b6eb7bab692b1baa77ef8"
WASI_BUILTINS_URL = "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-25/libclang_rt.builtins-wasm32-wasi-25.0.tar.gz"
WASI_BUILTINS_SHA = "13aca55665321200b9659b292615adf5110ace9e891ab94511badd970553ca18"


def show(_handle, kind, text):
    """Passes on what a command says (1 is its output, 2 its errors), so a red job names its cause."""
    if kind < 3 and trim(text) != "":
        print(text)


def status_of(ended: Result[int, str]):
    """Exit code, or -1 for none (accepts both 0.51.2 bare int and Result[int, str])."""
    return unwrap_or(ended, -1)


def run(command):
    match spawnProcess(command, show):
        case Success(value=handle):
            code = status_of(awaitProcess(handle))
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def check_linux_x64():
    return run('[ "$(uname -sm)" = "Linux x86_64" ]')


def install_apt():
    return run("""set -euo pipefail
bash scripts/ci/install-tools.sh shell compiler wasm wasmtime
sudo apt-get -o Acquire::Retries=3 install -y hyperfine ocaml-nox dotnet-sdk-10.0 zlib1g-dev time unzip
command -v ghc >/dev/null || sudo apt-get -o Acquire::Retries=3 install -y ghc
""")


def install_wasi_builtins():
    return run(f"""set -euo pipefail
builtins=$(mktemp -d); trap 'rm -rf "$builtins"' EXIT
bash scripts/ci/fetch.sh "$builtins/rt.tar.gz" '{WASI_BUILTINS_URL}' '{WASI_BUILTINS_SHA}'
tar -xzf "$builtins/rt.tar.gz" -C "$builtins" --strip-components=1
sudo install -D -m 0644 "$builtins/libclang_rt.builtins-wasm32.a" "$(clang --target=wasm32-wasip1 --rtlib=compiler-rt -print-libgcc-file-name)"
""")


def unpack_opt(name, url, sha, flags, check_cmd, path_dir):
    add_path = f'[ -z "${{GITHUB_PATH:-}}" ] || echo "{path_dir}" >> "$GITHUB_PATH"' if path_dir != "" else ":"
    return run(f"""set -euo pipefail
archive=$(mktemp); trap 'rm -f "$archive"' EXIT
bash scripts/ci/fetch.sh "$archive" '{url}' '{sha}'
sudo mkdir -p '/opt/{name}'
sudo tar -xf "$archive" -C '/opt/{name}' {flags}
{add_path}
{check_cmd}
""")


def install_dart():
    url = f"https://storage.googleapis.com/dart-archive/channels/stable/release/{DART_VERSION}/sdk/dartsdk-linux-x64-release.zip"
    return run(f"""set -euo pipefail
dart=$(mktemp -d); trap 'rm -rf "$dart"' EXIT
bash scripts/ci/fetch.sh "$dart/dart.zip" '{url}' '{DART_SHA}'
sudo unzip -q "$dart/dart.zip" -d /opt
[ -z "${{GITHUB_PATH:-}}" ] || echo "/opt/dart-sdk/bin" >> "$GITHUB_PATH"
/opt/dart-sdk/bin/dart --version
""")


def install_archives():
    codon_url = f"https://github.com/exaloop/codon/releases/download/v{CODON_VERSION}/codon-linux-x86_64.tar.gz"
    blood_url = f"https://github.com/anomalyco/blood/releases/download/v{BLOOD_VERSION}/blood-{BLOOD_VERSION}-linux-x86_64.tar.gz"
    rattle_url = f"https://github.com/rattle-foundation/rattle/releases/download/v{RATTLE_VERSION}/rattle-x86_64-linux.tar.xz"
    rattle_flags = "--xz --strip-components=1 --exclude='rattle-x86_64-linux/prove' --exclude='rattle-x86_64-linux/antt*' --exclude='rattle-x86_64-linux/lib'"
    return (
        unpack_opt("codon", codon_url, CODON_SHA, "--gzip --strip-components=1", "/opt/codon/bin/codon --version", "/opt/codon/bin") == 0
        and unpack_opt("blood", blood_url, BLOOD_SHA, "--gzip", "/opt/blood/blood -V", "/opt/blood") == 0
        and unpack_opt("rattle", rattle_url, RATTLE_SHA, rattle_flags, "/opt/rattle/cargo-rattle --version", "") == 0
        and install_dart() == 0
    )


def report():
    ok = check_linux_x64() == 0 and install_apt() == 0 and install_wasi_builtins() == 0 and install_archives()
    return "install-tools: ok, 0 failed" if ok else "install-tools: setup failed, 1 failed"


print(report())
