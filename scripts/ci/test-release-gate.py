#!/usr/bin/env python3
"""Decision table for release.yml's `release-complete` backstop.

That job is the only thing standing between a release that published nothing and
a green tick, and it runs exactly once per tag — on a tag, where a mistake in it
is discovered by users. So its logic is exercised here against fabricated job
results instead of being trusted.

The shell under test is read out of the workflow rather than copied, so there is
one implementation: edit the gate and this runs the edited gate. If the step's
shape changes so the body can no longer be found, that is a failure too — a test
that silently stops testing is worse than no test.
"""
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import tarfile
import tempfile

WORKFLOW = pathlib.Path(".github/workflows/release.yml")
STEP = "Assert the release actually happened"
RUN_BLOCK = re.compile(r"^ {8}run: \|\n(?P<body>(?: {10}.*\n|\n)*)", re.MULTILINE)

# Jobs whose outcome the gate is asked about, in the order the table lists them.
JOBS = (
    "build",
    "github-release",
    "brew",
    "scoop",
    "vsix",
    "publish-marketplace",
    "publish-openvsx",
    "deploy-site",
    "deploy-webcompiler",
)
ALWAYS_RUN = ("scope", "version", "preflight", "audit")

OK, SKIP, FAIL, CANCEL = "success", "skipped", "failure", "cancelled"

# Each row is label | expected verdict | nine job outcomes | five scope flags.
# S/K/F/C mean success/skipped/failure/cancelled; 1/0 mean true/false.
# A cancelled job outside a tag's required set still fails the global sweep.
ROWS = """full release, every channel published|pass|SSSSSSSSS|11110
full release, Homebrew silently skipped|fail|SSKSSSSSS|11110
full release, a build leg failed|fail|FKKKKKKSK|11110
full release, web compiler deploy failed|fail|SSSSSSSSF|11110
full release, a job was cancelled|fail|SSSCSSSSS|11110
website-only tag, site deployed|pass|KKKKKKKSK|00010
website-only tag, site silently skipped|fail|KKKKKKKKK|00010
website-only tag, an unrequired job was cancelled|fail|CKKKKKKSK|00010
prerelease leaves the live site alone|pass|SSSSSSSKS|11111
prerelease, Open VSX skipped|fail|SSSSSSKKS|11111
vsix-only tag, extension published|pass|SKKKSSSKK|01100
vsix-only tag, Marketplace skipped|fail|SKKKSKSKK|01100
a job that should always run did not|fail|SSSSSSSSS|11110
audit skipped on full release|fail|SSSSSSSSS|11110
audit skipped on website release|fail|KKKKKKKSK|00010
audit skipped on prerelease|fail|SSSSSSSKS|11111
audit skipped on extension release|fail|SKKKSSSKK|01100
audit failed on full release|fail|SSSSSSSSS|11110"""


def case(row):
    label, verdict, outcomes, flags = row.split("|")
    assert len(outcomes) == len(JOBS) and len(flags) == 5, label
    statuses = {"S": OK, "K": SKIP, "F": FAIL, "C": CANCEL}
    return (label, verdict == "pass", tuple(statuses[code] for code in outcomes),
            *("true" if flag == "1" else "false" for flag in flags))


TABLE = tuple(case(row) for row in ROWS.splitlines())


def step_script(text, step):
    """Read the actual workflow shell body, never a copy of its implementation."""
    at = text.find(f"- name: {step}\n")
    if at == -1:
        sys.exit(f"{WORKFLOW}: no step named {step!r}")
    block = RUN_BLOCK.search(text, at)
    if block is None:
        sys.exit(f"{WORKFLOW}: found {step!r} but no `run: |` body under it")
    return "".join(line[10:] if line.startswith(" " * 10) else line
                   for line in block.group("body").splitlines(keepends=True))


def gate_script(text):
    body = step_script(text, STEP)
    if "release-complete" not in text or "required=" not in body:
        sys.exit(f"{WORKFLOW}: the extracted body is not the backstop — the parser is broken")
    return body


NATIVE_ARCHIVES = tuple(f"lib{name}{mode}.a" for name in ("fiber_runtime", "http_runtime")
                        for mode in ("_ownership", "_gc", "_arc"))
# Linux and macOS tarballs carry the wasm32 runtimes too (#420).
WASM_ARCHIVES = ("libosprey_runtime_wasm_arc.a", "libosprey_runtime_wasm_ownership.a")
# Hunt's symbolic runtime ships in every Linux and macOS tarball (#443).
HUNT_RUNTIME = ("libosprey_runtime_klee_gc.bc", "libosprey_runtime_klee_arc.bc", "libosprey_gc_roots.so")
APPLE_ARCHIVES = tuple(f"libosprey_runtime_{target}{mode}.a" for target in ("ios", "ios_sim", "macos")
                       for mode in ("_ownership", "_arc"))


# Downstream builds only from released assets (#481): the WASI shim everywhere, the proof kit on Linux/macOS.
LEAN_MODEL = ("lean-toolchain", "LlvmSubset.lean", "OwnershipLedger.lean", "LlvmSubset/Syntax.lean")
PROOF_KIT = ("wasi-shim.mjs", "proof-tools/ir_lean", *(f"proof-tools/lean-model/{name}" for name in LEAN_MODEL))
# The stand-in compiler builds a stand-in ir_lean that prints its usage, as the real one does.
FAKE_OSPREY = """#!/bin/sh
while [ "$1" != -o ]; do shift; done
mkdir -p "$(dirname "$2")" && printf '#!/bin/sh\\necho "usage: ir_lean <module.mlir> <Namespace>"\\n' > "$2" && chmod +x "$2"
"""


def lay_package_fixture(root, archives, empty_archive, hunt):
    tools = root/"src/toolchain/benchmarks/proof/tools"
    for folder in ("target/release", "src/toolchain/compiler/lib", "src/toolchain/compiler/bin",
                   "src/osprey/examples/wasm", tools/"LlvmSubset"):
        (root/folder).mkdir(parents=True)
    (root/"target/release/osprey").write_text(FAKE_OSPREY)
    (root/"target/release/osprey").chmod(0o755)
    (root/"src/osprey/examples/wasm/wasi-shim.mjs").write_text("shim")
    for name in LEAN_MODEL:
        (tools/name).write_text("-- lean")
    for name in (*NATIVE_ARCHIVES, *WASM_ARCHIVES, *archives):
        (root/"src/toolchain/compiler/lib"/name).write_text("" if name == empty_archive else "archive")
    for name in hunt:
        (root/"src/toolchain/compiler/bin"/name).write_text("runtime")


def package_result(text, platform, archives, empty_archive="", hunt=HUNT_RUNTIME):
    """Runs the Package step in a stand-in tree; returns the run and the tarball's member names."""
    script = step_script(text, "Package")
    for key, value in {"needs.version.outputs.version": "0.0.0-test", "matrix.platform": platform,
                       "runner.os": "macOS" if platform.startswith("darwin") else "Linux"}.items():
        script = script.replace("${{ " + key + " }}", value)
    with tempfile.TemporaryDirectory(prefix="osprey-release-") as directory:
        root = pathlib.Path(directory)
        lay_package_fixture(root, archives, empty_archive, hunt)
        result = subprocess.run(["bash", "-euo", "pipefail", "-c", script], cwd=root, capture_output=True, text=True)
        tarball = root/f"dist/osprey-0.0.0-test-{platform}.tar.gz"
        members = tarfile.open(tarball).getnames() if tarball.exists() else []
        return result, [name.split("/", 1)[-1] for name in members]


def package_failures(text):
    cases = [("Linux without Apple SDK archives", "linux-x64", (), True),
             ("Darwin with all Apple archives", "darwin-arm64", APPLE_ARCHIVES, True)]
    cases.extend((f"Darwin missing {missing}", "darwin-arm64",
                  tuple(name for name in APPLE_ARCHIVES if name != missing), False)
                 for missing in APPLE_ARCHIVES)
    failures = []
    cases.extend((f"Darwin empty {empty}", "darwin-arm64", APPLE_ARCHIVES, False, empty)
                 for empty in APPLE_ARCHIVES)
    for label, platform, archives, expected, *empty in cases:
        result, members = package_result(text, platform, archives, *empty)
        missing = [name for name in PROOF_KIT if expected and name not in members]
        if (result.returncode == 0) != expected or missing:
            failures.append(f"{label}: unexpected packaging result {missing}\n{result.stdout}{result.stderr}")
        else:
            print(f"  ok   {label}")
    for platform, archives in (("linux-x64", ()), ("darwin-arm64", APPLE_ARCHIVES)):
        for missing in HUNT_RUNTIME:
            label = f"{platform} missing {missing}"
            result, _ = package_result(text, platform, archives,
                                       hunt=tuple(name for name in HUNT_RUNTIME if name != missing))
            if result.returncode == 0:
                failures.append(f"{label}: packaged without Hunt's runtime")
            else:
                print(f"  ok   {label}")
    if "run: make _runtime_ios _runtime_ios_sim _runtime_macos" not in text:
        failures.append("Darwin build must compile all supported Apple runtime archives")
    # The package manager is Nimblesite/osprey-packages' to ship [REPO-SPLIT].
    if re.search(r"cp [^\n]*(osprey-pkg|osprey-registry|package-workspace)|packages/manager|actions/downstream|package-workspace-wasm", text):
        failures.append("the release builds or ships the package manager, which osprey-packages ships")
    # The proof workbench and @osprey/native are Nimblesite/osprey-native's [REPO-SPLIT-NATIVE-APPS]:
    # the release never builds them, it only picks up the pinned deployed release [WORKBENCH-VSIX-PICKUP].
    if re.search(r"native-source|src/osprey/workbench|workbench-proof-assets|osprey [^\n]*workbench", text):
        failures.append("the release builds the proof workbench, which osprey-native builds and deploys")
    return failures


STAGE_STEP = "Stage bundled compiler + manifest"


def stage_fixture(root, target, version):
    """Lay out the staging inputs: the compiler tarball and the Shipwright manifest."""
    payload = root/"dist"/f"osprey-{version}-{target}"
    payload.mkdir(parents=True)
    (payload/"osprey").write_text("binary")
    with tarfile.open(root/"dist"/f"osprey-{version}-{target}.tar.gz", "w:gz") as archive:
        archive.add(payload, arcname=payload.name)
    (root/".github").mkdir(exist_ok=True)
    (root/".github/shipwright.json").write_text('{"product": {"version": "0.0.0"}, "components": []}')
    return workbench_fixture(root)


WORKBENCH_ABI = "ab" * 32
WORKBENCH_PARTS = {"workbench.wasm": "module", "workbench/lessons/catalogue.json": "{}",
                   "vscode-host.json": '{"key": "workbench"}', "bundle.json": json.dumps({"abi": WORKBENCH_ABI})}


def workbench_fixture(root, abi=WORKBENCH_ABI):
    """Lay out a stand-in deployed workbench release, the real pickup script, its pin and this compiler's ABI."""
    release = root/"release"
    for name, content in WORKBENCH_PARTS.items():
        (release/name).parent.mkdir(parents=True, exist_ok=True)
        (release/name).write_text(content)
    archive = root/"osprey-workbench-any.tar.gz"
    with tarfile.open(archive, "w:gz") as packed:
        for name in WORKBENCH_PARTS:
            packed.add(release/name, arcname=name)
    (root/"scripts/ci").mkdir(parents=True)
    (root/"scripts/ci/workbench-bundle.sh").write_text(pathlib.Path("scripts/ci/workbench-bundle.sh").read_text())
    (root/"scripts/ci/workbench-release").write_text(f"tag=v0.0.0\nsha256={hashlib.sha256(archive.read_bytes()).hexdigest()}\n")
    header = root/"src/toolchain/compiler/runtime/native_abi.h"
    header.parent.mkdir(parents=True)
    header.write_text(f'#define TD_SHARED_FINGERPRINT_32 "{abi}"\n')
    return archive


def staging_failures(text, target="linux-x64", version="0.0.0-test"):
    """Run the real staging shell: it bundles the compiler, the stamped manifest and the pinned workbench release,
    and refuses a release whose digest or native ABI is not the pinned one."""
    script = step_script(text, STAGE_STEP)
    for key, value in {"needs.version.outputs.version": version, "matrix.target": target}.items():
        script = script.replace("${{ " + key + " }}", value)
    with tempfile.TemporaryDirectory(prefix="osprey-stage-") as directory:
        root = pathlib.Path(directory)
        archive = stage_fixture(root, target, version)
        stage = lambda: subprocess.run(["bash", "-euo", "pipefail", "-c", script], cwd=root, capture_output=True, text=True,
                                       env={"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "VERSION": version, "WORKBENCH_BUNDLE": str(archive)})
        result = stage()
        bundle = root/"src"/"toolchain"/"vscode-extension"/"bin"/target
        if result.returncode != 0:
            return [f"release packaging does not stage the bundle\n{result.stdout}{result.stderr}"]
        failures = []
        if (bundle/"osprey").read_text() != "binary":
            failures.append("release packaging does not stage the compiler")
        if '"version": "0.0.0-test"' not in (root/"src"/"toolchain"/"vscode-extension"/"shipwright.json").read_text():
            failures.append("release packaging does not stamp shipwright.json with the release version")
        staged = bundle/"apps"/"workbench"
        if any(not (staged/name).is_file() or (staged/name).read_text() != content for name, content in WORKBENCH_PARTS.items()):
            failures.append("release packaging does not stage the pinned workbench release whole")
        header = root/"src/toolchain/compiler/runtime/native_abi.h"
        header.write_text(header.read_text().replace(WORKBENCH_ABI, "cd" * 32))
        if stage().returncode == 0:
            failures.append("release packaging staged a workbench built for another native ABI")
        header.write_text(header.read_text().replace("cd" * 32, WORKBENCH_ABI))
        archive.write_bytes(archive.read_bytes() + b"tampered")
        if stage().returncode == 0:
            failures.append("release packaging staged a workbench release that is not the pinned digest")
        return failures


def run(script, results, scope, summary):
    env = {
        "PATH": "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin",
        "GITHUB_STEP_SUMMARY": summary,
        "RESULTS": json.dumps(results),
        "WANT_FULL": scope[0], "WANT_BUILD": scope[1], "WANT_VSIX": scope[2],
        "WANT_SITE": scope[3], "IS_PRERELEASE": scope[4],
    }
    done = subprocess.run(["bash", "-c", script], env=env, capture_output=True, text=True)
    return done.returncode == 0, done.stdout + done.stderr


def case_results(label, outcomes):
    results = {job: {"result": OK} for job in ALWAYS_RUN}
    if label.startswith("a job that should always run"):
        results["preflight"] = {"result": SKIP}
    if label.startswith("audit skipped"):
        results["audit"] = {"result": SKIP}
    if label.startswith("audit failed"):
        results["audit"] = {"result": FAIL}
    results.update({job: {"result": r} for job, r in zip(JOBS, outcomes)})
    return results


def decision_failures(script, summary):
    failures = []
    for label, expect_pass, outcomes, *scope in TABLE:
        passed, output = run(script, case_results(label, outcomes), scope, summary)
        if passed != expect_pass:
            failures.append(f"{label}: expected {'pass' if expect_pass else 'fail'}, got "
                            f"{'pass' if passed else 'fail'}\n{output}")
        else:
            print(f"  ok   {label}")
    return failures


WINDOWS_TOOLCHAIN = pathlib.Path(".github/actions/setup-windows-msys2/action.yml")
WINDOWS_TOOLCHAIN_STEP = "      - uses: ./.github/actions/setup-windows-msys2"


def pin_failures(where, text, indent):
    """The MinGW clang pin step in `text`, and that it exports OSPREY_CC."""
    pin = re.search(rf"^{indent}- name: Pin the MinGW clang[^\n]*", text, re.MULTILINE)
    if pin is None:
        return [f"{where}: pin the MinGW clang"]
    block = text[pin.end():].split(f"{indent}- name:", 1)[0]
    if 'echo "OSPREY_CC=$CC_PATH" >> "$GITHUB_ENV"' not in block:
        return [f"{where}: export the pinned compiler as OSPREY_CC"]
    return []


def windows_compiler_failures():
    """Windows CI pins the MinGW clang in the shared toolchain action, which the
    canaries' job sets up before they compile."""
    failures = []
    ci = pathlib.Path(".github/workflows/ci-windows.yml")
    text = ci.read_text()
    build = re.search(r"^      - name: App smoke canaries$", text, re.MULTILINE)
    setup = -1 if build is None else text.rfind(WINDOWS_TOOLCHAIN_STEP, 0, build.start())
    # The setup must be in the canaries' own job: no job header between them.
    if setup == -1 or re.search(r"^  [\w-]+:$", text[setup:build.start()], re.MULTILINE):
        failures.append(f"{ci}: pin MinGW clang before the Windows canaries compile")
    return failures + pin_failures(WINDOWS_TOOLCHAIN, WINDOWS_TOOLCHAIN.read_text(), "    ")


def main():
    text = WORKFLOW.read_text()
    failures = package_failures(text) + windows_compiler_failures() + staging_failures(text)
    with tempfile.NamedTemporaryFile(suffix=".md") as summary:
        failures.extend(decision_failures(gate_script(text), summary.name))
    if failures:
        print("\nrelease gate decision table: FAIL")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print("Windows compiler selection: OK (CI)")
    print(f"release gate decision table: OK ({len(TABLE)} cases)")
    print(f"release packaging: OK ({2 * len(APPLE_ARCHIVES) + 2 + 2 * len(HUNT_RUNTIME)} cases)")
    print("release VSIX staging: OK (compiler, stamped manifest, pinned workbench release)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
