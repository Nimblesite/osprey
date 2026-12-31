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
import json
import os
import pathlib
import re
import subprocess
import sys
import tarfile
import tempfile
import shutil

# The bash on PATH: Windows process creation searches System32 first, whose bash.exe is WSL's, not MSYS2's.
BASH = shutil.which("bash") or "bash"

WORKFLOW = pathlib.Path(".github/workflows/release.yml")
PUBLISH_WORKFLOW = pathlib.Path(".github/workflows/publish-packages.yml")
UNPUBLISHED = pathlib.Path("src/osprey/packages/unpublished.txt")
STEP = "Assert the release actually happened"
PLAN_STEP = "Refuse a package that is not one of ours; skip one already live with this source"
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
    "packages",
    "smoke",
)
ALWAYS_RUN = ("signed-off", "scope", "version", "preflight", "audit")

OK, SKIP, FAIL, CANCEL = "success", "skipped", "failure", "cancelled"

# Each row is label | expected verdict | ten job outcomes | five scope flags.
# S/K/F/C mean success/skipped/failure/cancelled; 1/0 mean true/false.
# A cancelled job outside a tag's required set still fails the global sweep.
ROWS = """full release, every channel published|pass|SSSSSSSSSS|11110
full release, Homebrew silently skipped|fail|SSKSSSSSSS|11110
full release, a build leg failed|fail|FKKKKKKSKF|11110
full release, site deploy failed|fail|SSSSSSSFSS|11110
full release, a job was cancelled|fail|SSSCSSSSSS|11110
full release, packages silently skipped|fail|SSSSSSSSKS|11110
full release, package publish failed|fail|SSSSSSSSFS|11110
full release, a smoke test was skipped|fail|SSSSSSSSSK|11110
full release, a smoke test failed|fail|SSSSSSSSSF|11110
website-only tag, site deployed|pass|KKKKKKKSKK|00010
website-only tag, site silently skipped|fail|KKKKKKKKKK|00010
website-only tag, an unrequired job was cancelled|fail|CKKKKKKSKK|00010
prerelease leaves the live site alone|pass|SSSSSSSKKK|11111
prerelease, Open VSX skipped|fail|SSSSSSKKKK|11111
vsix-only tag, extension published|pass|SKKKSSSKKK|01100
vsix-only tag, Marketplace skipped|fail|SKKKSKSKKK|01100
a job that should always run did not|fail|SSSSSSSSSS|11110
audit skipped on full release|fail|SSSSSSSSSS|11110
audit skipped on website release|fail|KKKKKKKSKK|00010
audit skipped on prerelease|fail|SSSSSSSKKK|11111
audit skipped on extension release|fail|SKKKSSSKKK|01100
audit failed on full release|fail|SSSSSSSSSS|11110"""


def case(row):
    label, verdict, outcomes, flags = row.split("|")
    assert len(outcomes) == len(JOBS) and len(flags) == 5, label
    statuses = {"S": OK, "K": SKIP, "F": FAIL, "C": CANCEL}
    return (label, verdict == "pass", tuple(statuses[code] for code in outcomes),
            *("true" if flag == "1" else "false" for flag in flags))


TABLE = tuple(case(row) for row in ROWS.splitlines())


def step_script(text, step, indent=8, workflow=WORKFLOW):
    """Read the actual workflow shell body, never a copy of its implementation."""
    at = text.find(f"name: {step}\n")
    if at == -1:
        sys.exit(f"{workflow}: no step named {step!r}")
    pattern = re.compile(rf"^ {{{indent}}}run: \|\n(?P<body>(?: {{{indent + 2}}}.*\n|\n)*)", re.MULTILINE)
    block = pattern.search(text, at)
    if block is None:
        sys.exit(f"{workflow}: found {step!r} but no `run: |` body under it")
    prefix = " " * (indent + 2)
    return "".join(line[len(prefix):] if line.startswith(prefix) else line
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


def runtime_archive(version):
    """A runtime archive that names the release it was built for [FFI-LINK-OWN-RUNTIME]."""
    return f"archive\nosprey-runtime-version={version}\n"


def lay_package_fixture(root, archives, empty_archive, hunt, foreign):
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
        (root/"src/toolchain/compiler/lib"/name).write_text(
            "" if name == empty_archive else runtime_archive("0.0.0-dev" if name == foreign else "0.0.0-test"))
    for name in hunt:
        (root/"src/toolchain/compiler/bin"/name).write_text("runtime")


def package_result(text, platform, archives, empty_archive="", hunt=HUNT_RUNTIME, foreign=""):
    """Runs the Package step in a stand-in tree; returns the run and the tarball's member names."""
    script = step_script(text, "Package")
    for key, value in {"needs.version.outputs.version": "0.0.0-test", "matrix.platform": platform,
                       "runner.os": "macOS" if platform.startswith("darwin") else "Linux"}.items():
        script = script.replace("${{ " + key + " }}", value)
    with tempfile.TemporaryDirectory(prefix="osprey-release-") as directory:
        root = pathlib.Path(directory)
        lay_package_fixture(root, archives, empty_archive, hunt, foreign)
        result = subprocess.run([BASH, "-euo", "pipefail", "-c", script], cwd=root, capture_output=True, text=True)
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
        for foreign in (*NATIVE_ARCHIVES, *WASM_ARCHIVES, *archives):
            label = f"{platform} with {foreign} of another release"
            result, _ = package_result(text, platform, archives, foreign=foreign)
            if result.returncode == 0 or f"{foreign} is not stamped with 0.0.0-test" not in result.stdout:
                failures.append(f"{label}: packaged an archive its compiler refuses")
            else:
                print(f"  ok   {label}")
    if "run: make _runtime_ios _runtime_ios_sim _runtime_macos" not in text:
        failures.append("Darwin build must compile all supported Apple runtime archives")
    # The package manager is Nimblesite/osprey-packages' to ship [REPO-SPLIT].
    if re.search(r"cp [^\n]*(osprey-pkg|osprey-registry|package-workspace)|packages/manager|actions/downstream|package-workspace-wasm", text):
        failures.append("the release builds or ships the package manager, which osprey-packages ships")
    # The proof workbench and @osprey/native are Nimblesite/osprey-native's [REPO-SPLIT-NATIVE-APPS]: the release
    # builds the workbench only from its locked registry package, once, and every VSIX leg bundles that build
    # [WORKBENCH-VSIX-PICKUP].
    if re.search(r"native-source|src/osprey/workbench|workbench-proof-assets", text):
        failures.append("the release builds the proof workbench from osprey-native's sources, not its registry package")
    # CIRCUIT BREAKER (#561): no workbench rides in the VSIX until Osprey Native builds with the new error model.
    if "workbench-bundle" in text or "osprey-apps" in text:
        failures.append("the release bundles the proof workbench while #561 holds it out")
    if "uses: ./.github/workflows/deploy-pages.yml" in text:
        failures.append("deploy-site must dispatch deploy-pages.yml via workflow_dispatch (actions/deploy-pages#383)")
    if "scripts/ci/dispatch-workflow.sh deploy-pages.yml" not in text:
        failures.append("deploy-site must wait on deploy-pages.yml through scripts/ci/dispatch-workflow.sh")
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


def staging_failures(text, target="linux-x64", version="0.0.0-test"):
    """Run the real staging shell: it bundles the compiler and the stamped manifest."""
    script = step_script(text, STAGE_STEP)
    for key, value in {"needs.version.outputs.version": version, "matrix.target": target}.items():
        script = script.replace("${{ " + key + " }}", value)
    with tempfile.TemporaryDirectory(prefix="osprey-stage-") as directory:
        root = pathlib.Path(directory)
        stage_fixture(root, target, version)
        result = subprocess.run([BASH, "-euo", "pipefail", "-c", script], cwd=root, capture_output=True, text=True,
                                env={"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "VERSION": version})
        bundle = root/"src"/"toolchain"/"vscode-extension"/"bin"/target
        if result.returncode != 0:
            return [f"release packaging does not stage the bundle\n{result.stdout}{result.stderr}"]
        failures = []
        if (bundle/"osprey").read_text() != "binary":
            failures.append("release packaging does not stage the compiler")
        if '"version": "0.0.0-test"' not in (root/"src"/"toolchain"/"vscode-extension"/"shipwright.json").read_text():
            failures.append("release packaging does not stamp shipwright.json with the release version")
        return failures


def run(script, results, scope, summary):
    env = {
        # jq's own directory first: on Windows it lives in MSYS2's /ucrt64/bin, outside this list.
        "PATH": os.pathsep.join([os.path.dirname(shutil.which("jq") or "/usr/bin"),
                                 "/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"]),
        "GITHUB_STEP_SUMMARY": summary,
        "RESULTS": json.dumps(results),
        "WANT_FULL": scope[0], "WANT_BUILD": scope[1], "WANT_VSIX": scope[2],
        "WANT_SITE": scope[3], "IS_PRERELEASE": scope[4],
    }
    done = subprocess.run([BASH, "-c", script], env=env, capture_output=True, text=True)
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
    core corpus job sets up before it compiles."""
    failures = []
    ci = pathlib.Path(".github/workflows/ci-windows.yml")
    text = ci.read_text()
    build = re.search(r"^      - name: Core language assertion corpus — GC$", text, re.MULTILINE)
    setup = -1 if build is None else text.rfind(WINDOWS_TOOLCHAIN_STEP, 0, build.start())
    # The setup must be in the corpus job itself: no job header between them.
    if setup == -1 or re.search(r"^  [\w-]+:$", text[setup:build.start()], re.MULTILINE):
        failures.append(f"{ci}: pin MinGW clang before the Windows corpus compiles")
    return failures + pin_failures(WINDOWS_TOOLCHAIN, WINDOWS_TOOLCHAIN.read_text(), "    ")


def lay_publish_plan_fixture(root, verdict):
    for pkg in ("demo", "issue_graph"):
        (root / "src/osprey/packages" / pkg).mkdir(parents=True)
        (root / "src/osprey/packages" / pkg / "osprey.toml").write_text(f'[package]\nname = "@osprey/{pkg}"\n')
    (root / "src/osprey/packages/unpublished.txt").write_text("issue_graph\n")
    (root / "scripts/ci").mkdir(parents=True)
    answer = f"console.log({verdict!r})" if verdict else "process.exit(1)"
    (root / "scripts/ci/package-source.mjs").write_text(answer + "\n")


def run_publish_plan(script, requested, verdict):
    with tempfile.TemporaryDirectory(prefix="osprey-pubplan-") as directory:
        root = pathlib.Path(directory)
        lay_publish_plan_fixture(root, verdict)
        out = root / "github_output"
        out.write_text("")
        env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "REQUESTED": requested, "GITHUB_OUTPUT": str(out)}
        res = subprocess.run([BASH, "-euo", "pipefail", "-c", script], cwd=root, env=env, capture_output=True, text=True)
        return res, out.read_text()


def publish_plan_failures():
    failures = []
    held = {line.strip() for line in UNPUBLISHED.read_text().splitlines() if line.strip() and not line.startswith("#")}
    if "issue_graph" not in held:
        failures.append(f"{UNPUBLISHED}: issue_graph is an internal tool and must stay unpublished")
    script = step_script(PUBLISH_WORKFLOW.read_text(), PLAN_STEP, indent=8, workflow=PUBLISH_WORKFLOW)
    cases = [
        ("refuses unpublished package", "issue_graph", "changed x", False, None),
        ("publishes a package whose source is not live", "demo", "changed src/a.osp changed", True, 'packages=["demo"]'),
        ("skips a package live with this source", "demo", "live e1.r10", True, "packages=[]"),
        ("stops when the registry cannot answer", "demo", None, False, None),
    ]
    for label, requested, verdict, expect_ok, expect_out in cases:
        res, out = run_publish_plan(script, requested, verdict)
        ok = (res.returncode == 0) == expect_ok and (expect_out is None or expect_out in out)
        if not ok:
            failures.append(f"publish plan ({label}): rc={res.returncode} out={out!r}\n{res.stdout}{res.stderr}")
        else:
            print(f"  ok   publish plan: {label}")
    return failures


def homebrew_formula_failures(text):
    """Runs the Write formula step and verifies Formula/osprey.rb installs
    every runtime artifact the tarball ships (#636)."""
    script = step_script(text, "Write formula")
    with tempfile.TemporaryDirectory(prefix="osprey-brew-") as directory:
        root = pathlib.Path(directory)
        (root / "dist").mkdir()
        for platform, digest in (("darwin-arm64", "a" * 64), ("linux-x64", "b" * 64)):
            (root / "dist" / f"osprey-0.0.0-test-{platform}.tar.gz.sha256").write_text(
                f"{digest}  osprey-0.0.0-test-{platform}.tar.gz\n"
            )
        env = {
            "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "VERSION": "0.0.0-test",
            "PRODUCT_REPO": "Nimblesite/osprey",
            "DESCRIPTION": "Osprey",
            "HOMEPAGE": "https://ospreylang.dev",
        }
        res = subprocess.run([BASH, "-euo", "pipefail", "-c", script], cwd=root, env=env, capture_output=True, text=True)
        if res.returncode != 0:
            return [f"Write formula failed:\n{res.stdout}{res.stderr}"]
        formula_path = root / "tap/Formula/osprey.rb"
        formula = formula_path.read_text()
        failures = []
        if shutil.which("ruby"):
            syntax = subprocess.run(["ruby", "-c", str(formula_path)], capture_output=True, text=True)
            if syntax.returncode != 0:
                failures.append(f"Formula/osprey.rb Ruby syntax error:\n{syntax.stdout}{syntax.stderr}")
        for required in ('lib*.a', 'lib*.bc', 'lib*.so', 'wasi-shim.mjs', 'proof-tools'):
            if required not in formula:
                failures.append(f"Homebrew formula drops `{required}` shipped in release tarballs (#636)")
        smoke = pathlib.Path("scripts/ci/release-smoke.sh").read_text()
        for artifact in ("libosprey_runtime_klee_gc.bc", "libosprey_runtime_klee_arc.bc", "libosprey_gc_roots.so", "wasi-shim.mjs", "proof-tools/ir_lean"):
            if artifact not in smoke:
                failures.append(f"release-smoke.sh smoke_brew does not verify `{artifact}` (#636)")
        return failures


def main():
    text = WORKFLOW.read_text()
    failures = (
        package_failures(text)
        + homebrew_formula_failures(text)
        + windows_compiler_failures()
        + staging_failures(text)
        + publish_plan_failures()
    )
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
    print("release VSIX staging: OK (compiler, stamped manifest)")
    print("Homebrew formula artifacts: OK (lib*.a, lib*.bc, lib*.so, wasi-shim.mjs, proof-tools)")
    print("publish plan: OK (unpublished guard + live-catalog skip check)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
