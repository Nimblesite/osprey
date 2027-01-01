# osprey: flavor=python
"""[BENCH-RELEASE] Installs a release's Linux compiler and runtime archives where a build leaves them,
so a job measures or uses exactly what shipped instead of building it again.

Later steps of a CI job see OSPREY_VERSION and OSPREY_PREBUILT in GITHUB_ENV.
Run: RELEASE_TAG=v0.52.2 osprey-release scripts/ci/take-release.py --run --quiet
(when RELEASE_TAG is unset or empty, takes the latest GitHub Release tag).
"""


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


def install_script():
    return """set -euo pipefail
tag="${RELEASE_TAG:-$(gh release view --json tagName -q .tagName)}"
test -n "$tag"
ver="${tag#v}"
name="osprey-${ver}-linux-x64"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
gh release download "$tag" -p "$name.tar.gz" -D "$dir"
tar -xzf "$dir/$name.tar.gz" -C "$dir"
mkdir -p target/release src/toolchain/compiler/bin src/toolchain/compiler/lib
install -m 0755 "$dir/$name/osprey" target/release/osprey
cp "$dir/$name"/lib*.a src/toolchain/compiler/bin/
cp "$dir/$name"/lib*.a src/toolchain/compiler/lib/
target/release/osprey --version | grep -Fx "osprey ${ver}"
printf 'OSPREY_VERSION=%s\\nOSPREY_PREBUILT=1\\n' "$ver" >> "${GITHUB_ENV:-/dev/null}"
"""


def report():
    code = run(install_script())
    return "take-release: ok, 0 failed" if code == 0 else "take-release: download or verify failed, 1 failed"


print(report())
