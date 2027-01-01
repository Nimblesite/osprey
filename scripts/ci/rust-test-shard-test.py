# osprey: flavor=python
"""[CI-PHASES] Tests scripts/ci/rust-test-shard.py with stub binaries and stub llvm-profdata/llvm-cov.
Run: OSPREY_BIN=<compiler> osprey scripts/ci/rust-test-shard-test.py --run, from the root. Ends in `, 0 failed`.
"""

ROOT = "target/rust-test-shard-test"
FAKE_BIN = f"{ROOT}/fakebin"
OUT = f"{ROOT}/out.txt"
TAB = "\t"
NL = "\n"
ONE_OK = "1 binaries, 0 failed"


def ignore(_handle, _kind, _text):
    pass


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def put(path, content):
    match writeFile(path, content):
        case Success():
            return 0
        case Error:
            return 1


def stub_tools(cwd):
    llbin = f"{FAKE_BIN}/lib/rustlib/fakehost/bin"
    rustc = f"#!/bin/sh{NL}if [ \"$1\" = --print ]; then echo \"{cwd}/{FAKE_BIN}\"; else echo 'host: fakehost'; fi{NL}"
    prof = f"#!/bin/sh{NL}cp \"$4\" \"{cwd}/{ROOT}/profraw-list.txt\"{NL}touch \"$6\"{NL}"
    cov = f"#!/bin/sh{NL}printf '%s\\n' \"$*\" > \"{cwd}/{ROOT}/cov-args.txt\"{NL}echo 'SF:ok.rs'{NL}echo 'end_of_record'{NL}"
    # bash, because dash drops CARGO_BIN_EXE_code-rules: it keeps no variable with a hyphen.
    exe = f"#!/usr/bin/env bash{NL}test -d \"$CARGO_TARGET_TMPDIR\" || exit 9{NL}printf '%s|%s|%s|%s\\n' \"$CARGO_PKG_NAME\" \"$(printenv CARGO_BIN_EXE_code-rules)\" \"$CARGO_BIN_EXE_osprey\" \"$*\" >> \"{cwd}/{ROOT}/ran.txt\"{NL}touch \"$LLVM_PROFILE_FILE\"{NL}echo told-by-the-test >&2{NL}exit \"${{STUB_EXIT:-0}}\"{NL}"
    _m = run(f"rm -rf '{ROOT}' && mkdir -p '{llbin}' '{ROOT}/mdir' '{ROOT}/build-profraw' && touch '{ROOT}/build-profraw/b.profraw'")
    _w = put(f"{FAKE_BIN}/rustc", rustc) + put(f"{llbin}/llvm-profdata", prof) + put(f"{llbin}/llvm-cov", cov) + put(f"{FAKE_BIN}/stub-exe", exe)
    return run(f"chmod +x '{FAKE_BIN}/rustc' '{llbin}/llvm-profdata' '{llbin}/llvm-cov' '{FAKE_BIN}/stub-exe'")


def fixture_manifest(cwd):
    e = f"{cwd}/{FAKE_BIN}/stub-exe"
    m = f"{cwd}/{ROOT}/mdir"
    rows = [
        f"osprey-ast{TAB}lib{TAB}osprey_ast{TAB}{m}{TAB}{e}",
        f"osprey-zed{TAB}cdylib{TAB}osprey_zed{TAB}{m}{TAB}{e}",
        f"osprey-cli{TAB}test{TAB}python_packages{TAB}{m}{TAB}{e}",
        f"osprey-cli{TAB}test{TAB}corpus{TAB}{m}{TAB}{e}",
        f"osprey-cli{TAB}test{TAB}fiber_suite{TAB}{m}{TAB}{e}",
        f"osprey-cli{TAB}test{TAB}project_e2e{TAB}{m}{TAB}{e}",
        f"osprey-cli{TAB}lib{TAB}osprey_cli{TAB}{m}{TAB}{e}",
    ]
    return join(rows, NL) + NL


def invoke(shard, manifest_text, extra_env, cwd):
    _m = put(f"{ROOT}/manifest.tsv", manifest_text)
    _b = put(f"{ROOT}/bins.tsv", f"osprey{TAB}{cwd}/{FAKE_BIN}/osprey{NL}code-rules{TAB}{cwd}/{FAKE_BIN}/code-rules{NL}")
    _s = put(f"{ROOT}/build-scripts.txt", f"{cwd}/{FAKE_BIN}/build_script_build{NL}")
    _c = run(f"rm -rf '{ROOT}/ran.txt' '{ROOT}/cov-args.txt' '{ROOT}/lcov.info' '{ROOT}/profraw-list.txt' '{ROOT}/target-tmp'")
    env_vars = f"PATH=\"{cwd}/{FAKE_BIN}:$PATH\" RUST_SHARD={shard} RUST_MANIFEST='{ROOT}/manifest.tsv' RUST_BINS='{ROOT}/bins.tsv' RUST_BUILD_SCRIPTS='{ROOT}/build-scripts.txt' RUST_BUILD_PROFRAW='{ROOT}/build-profraw' RUST_TARGET_TMPDIR='{ROOT}/target-tmp' RUST_LCOV='{ROOT}/lcov.info' RUST_LOG='{ROOT}/shard.log' RUST_PROFRAW_DIR='{ROOT}/profraw' {extra_env}"
    _r = run(f"{env_vars} \"${{OSPREY_BIN:-target/release/osprey}}\" scripts/ci/rust-test-shard.py --run --quiet > '{OUT}' 2>&1")
    return last_line(unwrap_or(readFile(OUT), ""))


def last_line(text):
    """CI judges the last line; the lines before it are what the tests said."""
    return foldList(lines(trim(text)), "", lambda _seen, line: trim(line))


def check_case(ok):
    return 0 if ok else 1


def check_primary(mf, cwd):
    p_out = invoke("packages", mf, "", cwd)
    p_ran = unwrap_or(readFile(f"{ROOT}/ran.txt"), "")
    c_out = invoke("corpus", mf, "", cwd)
    s_out = invoke("suites", mf, "", cwd)
    return [
        check_case(p_out == ONE_OK and contains(p_ran, "finished_fibers_are_reclaimed_in_every_backend") and contains(p_ran, f"{cwd}/{FAKE_BIN}/code-rules")),
        check_case(c_out == ONE_OK),
        check_case(s_out == ONE_OK),
    ]


def check_rest(mf, cwd):
    rc_out = invoke("rest-crates", mf, "", cwd)
    rc_cov = unwrap_or(readFile(f"{ROOT}/cov-args.txt"), "")
    rc_prof = unwrap_or(readFile(f"{ROOT}/profraw-list.txt"), "")
    rl_out = invoke("rest-cli", mf, "", cwd)
    rl_cov = unwrap_or(readFile(f"{ROOT}/cov-args.txt"), "")
    ds_out = invoke("downstream", mf, "RUST_FILTER=the_daw_renderer", cwd)
    ds_ran = unwrap_or(readFile(f"{ROOT}/ran.txt"), "")
    return [
        check_case(rc_out == "2 binaries, 0 failed" and contains(rc_cov, "build_script_build") and contains(rc_prof, "b.profraw")),
        check_case(rl_out == "4 binaries, 0 failed" and not contains(rl_cov, "build_script_build")),
        check_case(ds_out == ONE_OK and contains(ds_ran, "the_daw_renderer")),
    ]


def check_errors(cwd):
    f_out = invoke("suites", fixture_manifest(cwd), "STUB_EXIT=1", cwd)
    f_said = unwrap_or(readFile(OUT), "")
    f_lcov = unwrap_or(readFile(f"{ROOT}/lcov.info"), "")
    e_out = invoke("packages", f"osprey-ast{TAB}lib{TAB}osprey_ast{TAB}{cwd}/{ROOT}/mdir{TAB}{cwd}/{FAKE_BIN}/stub-exe{NL}", "", cwd)
    u_out = invoke("rest-crates", f"osprey-ast{TAB}bench{TAB}bad{TAB}{cwd}/{ROOT}/mdir{TAB}{cwd}/{FAKE_BIN}/stub-exe{NL}", "", cwd)
    return [
        check_case(f_out == "1 binaries, 1 failed" and contains(f_lcov, "SF:ok.rs") and contains(f_said, "told-by-the-test")),
        check_case(contains(e_out, "no binaries matched shard packages, 1 failed")),
        check_case(contains(u_out, "bench:bad: in no shard, 1 failed")),
    ]


def checked():
    cwd = trim(unwrap_or(env("PWD"), ""))
    _t = stub_tools(cwd)
    mf = fixture_manifest(cwd)
    checks = listConcat(listConcat(check_primary(mf, cwd), check_rest(mf, cwd)), check_errors(cwd))
    failed = foldList(checks, 0, lambda acc, n: acc + n)
    return f"{len(checks)} checks of rust-test-shard.py, {failed} failed"


match attempt(checked):
    case Success(value=report):
        print(report)
    case Error(message=_):
        print("an arithmetic fault stopped the test, 1 failed")
