# osprey: flavor=python
"""[CI-PHASES] Runs one shard of prebuilt instrumented Rust test executables and exports its LCOV report.

`build-rust-tests` compiles the workspace once with `-C instrument-coverage` and writes `RUST_MANIFEST`
(`pkg\tkind\tname\tmanifest_dir\texecutable`), `RUST_BINS` (`name\texecutable`) and `RUST_BUILD_SCRIPTS`.
Each `test-rust` job runs only its shard's executables here — zero Cargo recompilation — reading the shard
lists straight from `scripts/make/tests.mk`, never skipping a new crate or test file, always writing `RUST_LCOV`
even after a test failure, and ending on `<n> binaries, <f> failed`.
"""

NEWLINE = "\n"
TAB = "\t"
WORK = "target/rust-shard"
TESTS_MK = "scripts/make/tests.mk"
PACKAGES_FILES = ["python_packages", "fiber_lifetime"]
CORPUS_FILES = [
    "emitted_ir_is_wellformed",
    "examples_compile",
    "cross_flavor_ir_equiv",
    "example_warning_hygiene",
    "corpus",
    "annotations_suite",
]
DOWNSTREAM_TESTS = ["cli_e2e", "project_e2e"]


class TestBin:
    pkg: str
    kind: str
    name: str
    mdir: str
    exe: str


def show(_handle, kind, text):
    """Passes on what a command says (1 is its output, 2 its errors), so a red job names its cause."""
    if kind < 3 and trim(text) != "":
        print(text)


def text(path):
    return unwrap_or(readFile(path), "")


def run(command):
    match spawnProcess(command, show):
        case Success(value=handle):
            code = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def non_empty(rows):
    return filterList(rows, lambda r: trim(r) != "")


def tokens(line):
    return filterList(unwrap_or(split(trim(line), " "), []), lambda w: w != "")


def col(row, at):
    return unwrap_or(listGet(unwrap_or(split(row, TAB), []), at), "")


def parse_row(row):
    return TestBin(pkg=col(row, 0), kind=col(row, 1), name=col(row, 2), mdir=col(row, 3), exe=col(row, 4))


def mk_words(mk, var):
    prefix = f"{var} := "
    hits = filterList(lines(mk), lambda l: startsWith(l, prefix))
    raw = unwrap_or(listGet(hits, 0), "")
    return tokens(unwrap_or(replace(raw, prefix, ""), "")) if raw != "" else []


def all_skips(mk):
    a = listConcat(mk_words(mk, "RUST_SHARD_PACKAGES"), mk_words(mk, "RUST_SHARD_FIBERS"))
    b = listConcat(mk_words(mk, "RUST_SHARD_CORPUS"), mk_words(mk, "RUST_DOWNSTREAM_TESTS"))
    return listConcat(a, b)


def is_suite(row, suites):
    return row.pkg != "" and row.exe != "" and row.kind == "test" and listContains(suites, row.name)


def valid_kind(kind):
    return listContains(["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro", "bin", "test"], kind)


def belongs(shard, row, suites, single_pkg):
    if row.pkg == "" or row.exe == "" or not valid_kind(row.kind):
        return False
    elif shard == "packages":
        return row.kind == "test" and listContains(PACKAGES_FILES, row.name)
    elif shard == "corpus":
        return row.kind == "test" and listContains(CORPUS_FILES, row.name)
    elif shard == "suites":
        return is_suite(row, suites)
    elif shard == "rest-crates":
        return row.pkg != "osprey-cli" and not is_suite(row, suites)
    elif shard == "rest-cli":
        return row.pkg == "osprey-cli" and not is_suite(row, suites)
    elif shard == "downstream":
        return row.pkg == "osprey-cli" and ((row.kind == "bin" and row.name == "osprey") or (row.kind == "test" and listContains(DOWNSTREAM_TESTS, row.name)))
    elif shard == "single":
        return row.pkg == single_pkg
    else:
        return False


def shard_args(shard, mk):
    if shard == "packages":
        return join(listConcat(mk_words(mk, "RUST_SHARD_PACKAGES"), mk_words(mk, "RUST_SHARD_FIBERS")), " ")
    elif shard == "corpus":
        return join(mk_words(mk, "RUST_SHARD_CORPUS"), " ")
    elif shard == "rest-crates" or shard == "rest-cli":
        return join(mapList(all_skips(mk), lambda name: f"--skip {name}"), " ")
    elif shard == "downstream":
        return unwrap_or(env("RUST_FILTER"), join(mk_words(mk, "RUST_DOWNSTREAM_TESTS"), " "))
    else:
        return ""


def bin_env_args(bins_path):
    rows = non_empty(lines(text(bins_path)))
    return join(mapList(rows, lambda r: f"'CARGO_BIN_EXE_{col(r, 0)}={col(r, 1)}'"), " ")


def run_one(row, args, profraw, bin_env, log_path):
    header = f"==> [{row.pkg}] {row.kind}:{row.name}"
    cmd = f"set -o pipefail; echo '{header}' | tee -a '{log_path}'; ( cd '{row.mdir}' && env {bin_env} 'CARGO_MANIFEST_DIR={row.mdir}' 'CARGO_PKG_NAME={row.pkg}' 'CARGO_TARGET_TMPDIR={target_tmp()}' 'LLVM_PROFILE_FILE={profraw}/shard-%p-%14m.profraw' \"RUST_TEST_THREADS=${{RUST_TEST_THREADS:-4}}\" '{row.exe}' {args} ) 2>&1 | tee -a '{log_path}'"
    return run(cmd)


def object_flags(selected, bins_path, build_scripts, include_build):
    exes = mapList(selected, lambda r: r.exe)
    bins = mapList(non_empty(lines(text(bins_path))), lambda r: col(r, 1))
    scripts = non_empty(lines(text(build_scripts))) if include_build else []
    all_objs = listConcat(listConcat(exes, bins), scripts)
    return join(mapList(all_objs, lambda p: f"-object '{p}'"), " ")


def lcov_script(objs, copy_build, profraw, lcov):
    return f"""set -euo pipefail
{copy_build}
mkdir -p "$(dirname '{lcov}')"
sys=$(rustc --print sysroot)
host=$(rustc -vV | awk '/^host:/ {{print $2}}')
llbin="$sys/lib/rustlib/$host/bin"
ls '{profraw}'/*.profraw > '{WORK}/profraw.list'
"$llbin/llvm-profdata" merge -sparse -f '{WORK}/profraw.list' -o '{WORK}/merged.profdata'
esc=$(printf '%s' "$PWD" | sed 's/[.^$*+?()[{{\\\\|-]/\\\\&/g')
hes=$(printf '%s' "$HOME" | sed 's/[.^$*+?()[{{\\\\|-]/\\\\&/g')
re="/rustc/([0-9a-f]+|[0-9]+\\.[0-9]+\\.[0-9]+)/|^${{esc}}/src/toolchain(/.*)?/(tests|examples|benches)/|^${{esc}}/src/toolchain(/.*)?/(tests\\.rs|[0-9a-zA-Z_-]+[_-]tests\\.rs)\\$|^${{esc}}/target/llvm\\-cov\\-target(\\$|/)|^${{hes}}/\\.cargo/(registry|git)/|^${{hes}}/\\.rustup/toolchains(\\$|/)"
"$llbin/llvm-cov" export -format=lcov -instr-profile='{WORK}/merged.profdata' {objs} -ignore-filename-regex "$re" > '{lcov}.tmp'
mv -f '{lcov}.tmp' '{lcov}'
"""


def export_lcov(selected, bins_path, build_scripts, build_profraw, profraw, lcov, include_build):
    objs = object_flags(selected, bins_path, build_scripts, include_build)
    copy_build = f"if [ -d '{build_profraw}' ]; then cp '{build_profraw}'/*.profraw '{profraw}/' 2>/dev/null || true; fi" if include_build else ":"
    match writeFile(f"{WORK}/export.sh", lcov_script(objs, copy_build, profraw, lcov)):
        case Success():
            return run(f"bash {WORK}/export.sh")
        case Error:
            return 1


def uncovered(rows, suites):
    return filterList(rows, lambda r: not (belongs("suites", r, suites, "") or belongs("rest-crates", r, suites, "") or belongs("rest-cli", r, suites, "")))


def execute_shard(shard, rows, mk):
    suites = mk_words(mk, "RUST_SHARD_SUITES")
    single_pkg = unwrap_or(env("RUST_SINGLE_PKG"), "")
    selected = filterList(rows, lambda r: belongs(shard, r, suites, single_pkg))
    strays = uncovered(rows, suites)
    if shard == "rest-crates" and len(strays) > 0:
        return f"{join(mapList(strays, lambda r: f"{r.kind}:{r.name}"), ", ")}: in no shard, 1 failed"
    elif len(selected) == 0:
        return f"no binaries matched shard {shard}, 1 failed"
    else:
        return run_selected(shard, selected, mk)


def abs_path(path):
    cwd = trim(unwrap_or(env("PWD"), ""))
    return path if startsWith(path, "/") or cwd == "" else f"{cwd}/{path}"


def target_tmp():
    return abs_path(unwrap_or(env("RUST_TARGET_TMPDIR"), "target/llvm-cov-target/tmp"))


def run_selected(shard, selected, mk):
    bins_path = unwrap_or(env("RUST_BINS"), "target/rust-tests-bins.tsv")
    build_scripts = unwrap_or(env("RUST_BUILD_SCRIPTS"), "target/rust-tests-build-scripts.txt")
    build_profraw = abs_path(unwrap_or(env("RUST_BUILD_PROFRAW"), "target/llvm-cov-target/build-profraw"))
    lcov = abs_path(unwrap_or(env("RUST_LCOV"), "target/coverage/lcov.info"))
    log_path = abs_path(unwrap_or(env("RUST_LOG"), "target/logs/rust-test.log"))
    profraw = abs_path(unwrap_or(env("RUST_PROFRAW_DIR"), f"{WORK}/profraw"))
    args = shard_args(shard, mk)
    bin_env = bin_env_args(bins_path)
    prep = run(f"rm -rf '{WORK}' '{profraw}' && mkdir -p '{WORK}' '{profraw}' '{target_tmp()}' \"$(dirname '{log_path}')\" && : > '{log_path}'")
    if prep != 0:
        return "could not prepare shard workdir, 1 failed"
    else:
        codes = mapList(selected, lambda r: run_one(r, args, profraw, bin_env, log_path))
        failed = len(filterList(codes, lambda c: c != 0))
        include_build = shard == "rest-crates" or shard == "single"
        cov = 0 if shard == "downstream" else export_lcov(selected, bins_path, build_scripts, build_profraw, profraw, lcov, include_build)
        return f"{len(selected)} binaries, {failed} failed" if cov == 0 else f"lcov export failed (test failures: {failed}), 1 failed"


def main_report():
    shard = unwrap_or(env("RUST_SHARD"), "")
    manifest = unwrap_or(env("RUST_MANIFEST"), "target/rust-tests-manifest.tsv")
    rows = mapList(non_empty(lines(text(manifest))), parse_row)
    mk = text(TESTS_MK)
    if shard == "" or len(rows) == 0:
        return "RUST_SHARD or RUST_MANIFEST missing/empty, 1 failed"
    else:
        return execute_shard(shard, rows, mk)


def checked():
    match attempt(main_report):
        case Success(value=report):
            return report
        case Error(message=_):
            return "an arithmetic fault stopped the shard runner, 1 failed"


print(checked())
