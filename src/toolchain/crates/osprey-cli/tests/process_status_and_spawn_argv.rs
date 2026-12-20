//! End-to-end tests for termination status ([BUILTIN-PROCESS-STATUS], #788)
//! and killable argv spawns with file stdio ([BUILTIN-PROCESS-SPAWN-ARGV], #786).

#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn osprey_bin() -> &'static str {
    env!("CARGO_BIN_EXE_osprey")
}

fn run_osprey(file: &Path, memory: &str) -> Result<String, String> {
    let mut cmd = Command::new(osprey_bin());
    let _ = cmd
        .arg(file)
        .args(["--run", "--no-warnings", &format!("--memory={memory}")]);
    let out = cmd.output().map_err(|e| format!("run osprey: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{} ({memory}) failed (status {:?}):\nstdout: {}\nstderr: {}",
            file.display(),
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

const STATUS_PROBE_SOURCE: &str = r#"
fn onEvent(_pid, _kind, _data) = print("")

fn probeSpawn(cmd: string) -> int = match spawnProcess(cmd, onEvent) {
    Success { value: h } => {
        let code = awaitProcess(h)
        cleanupProcess(h)
        code
    }
    Error { message: _ } => -999
}

fn probeRun(cmd: string) -> string = match runArgv("sh", ["-c", cmd], "") {
    Success { value: h } => {
        let st = match runStatus(h) {
            Success { value: c } => "ok:${c}"
            Error { message: m } => "err:${m}"
        }
        let sig = match runSignal(h) {
            Success { value: s } => "${s}"
            Error { message: m } => "sigerr:${m}"
        }
        let _ = runFree(h) ?: 0
        let deadSt = match runStatus(h) {
            Success { value: _ } => "alive"
            Error { message: _ } => "dead"
        }
        let deadSig = match runSignal(h) {
            Success { value: _ } => "alive"
            Error { message: _ } => "dead"
        }
        "${st}|${sig}|${deadSt}|${deadSig}"
    }
    Error { message: m } => "spawnerr:${m}"
}

fn probeKill() -> int = match spawnProcess("sleep 30", onEvent) {
    Success { value: h } => {
        let _ = match killProcess(h) { Success => 0 Error { message: _ } => -1 }
        let code = awaitProcess(h)
        cleanupProcess(h)
        code
    }
    Error { message: _ } => -999
}

fn main() = {
    print("sp0=${probeSpawn("exit 0")} sp1=${probeSpawn("exit 1")} sp139=${probeSpawn("exit 139")}")
    print("spsig=${probeSpawn("kill -11 $$")},${probeSpawn("kill -6 $$")},${probeSpawn("kill -9 $$")}")
    print("r0=${probeRun("exit 0")}")
    print("r1=${probeRun("exit 1")}")
    print("r139=${probeRun("exit 139")}")
    print("r11=${probeRun("kill -11 $$")}")
    print("r6=${probeRun("kill -6 $$")}")
    print("r9=${probeRun("kill -9 $$")}")
    print("kill=${probeKill()}")
}
"#;

#[test]
fn termination_status_distinguishes_exit_codes_signals_and_kill_process() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("osprey-proc-status-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| format!("create temp dir: {e}"))?;

    let prog = dir.join("status_probe.osp");
    fs::write(&prog, STATUS_PROBE_SOURCE).map_err(|e| format!("write status probe: {e}"))?;

    for memory in ["gc", "arc"] {
        let stdout = run_osprey(&prog, memory)?;
        let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
        let [l0, l1, l2, l3, l4, l5, l6, l7, l8] = lines.as_slice() else {
            return Err(format!("{memory}: expected 9 lines, got:\n{stdout}"));
        };
        assert_eq!(*l0, "sp0=0 sp1=1 sp139=139", "{memory}");
        assert_eq!(*l1, "spsig=-11,-6,-9", "{memory}");
        assert_eq!(*l2, "r0=ok:0|0|dead|dead", "{memory}");
        assert_eq!(*l3, "r1=ok:1|0|dead|dead", "{memory}");
        assert_eq!(*l4, "r139=ok:139|0|dead|dead", "{memory}");
        assert!(
            l5.starts_with("r11=err:")
                && l5.contains("11")
                && l5.contains("SIGSEGV")
                && l5.ends_with("|11|dead|dead"),
            "{memory}: {l5}"
        );
        assert!(
            l6.starts_with("r6=err:")
                && l6.contains('6')
                && l6.contains("SIGABRT")
                && l6.ends_with("|6|dead|dead"),
            "{memory}: {l6}"
        );
        assert!(
            l7.starts_with("r9=err:")
                && l7.contains('9')
                && l7.contains("SIGKILL")
                && l7.ends_with("|9|dead|dead"),
            "{memory}: {l7}"
        );
        assert_eq!(*l8, "kill=-9", "{memory}");
    }

    drop(fs::remove_dir_all(&dir));
    Ok(())
}

fn spawn_argv_source(inp: &Path, outf: &Path, errf: &Path, cwd: &Path) -> String {
    format!(
        r#"
fn onEvent(_pid, kind, data) = match kind {{
    1 => print("OUT:${{data}}")
    2 => print("ERR:${{data}}")
    _ => print("")
}}

fn main() = {{
    let p1 = spawnArgv("cat", [], "", ["<{inp}", ">{outf}", "null"], onEvent)
    let c1 = match p1 {{
        Success {{ value: h }} => {{
            let st = awaitProcess(h)
            cleanupProcess(h)
            st
        }}
        Error {{ message: m }} => {{
            print("FAIL1:${{m}}")
            -1
        }}
    }}
    let excl = match spawnArgv("echo", ["overwrite"], "", ["null", ">{outf}", "null"], onEvent) {{
        Success {{ value: h }} => {{
            let _ = awaitProcess(h)
            cleanupProcess(h)
            "unexpected-success"
        }}
        Error {{ message: _ }} => "refused-excl"
    }}
    let p2 = spawnArgv("sh", ["-c", "echo err-line >&2"], "", ["null", "null", ">{errf}"], onEvent)
    let c2 = match p2 {{
        Success {{ value: h }} => {{
            let st = awaitProcess(h)
            cleanupProcess(h)
            st
        }}
        Error {{ message: _ }} => -1
    }}
    let p3 = spawnArgv("pwd", [], "{cwd}", ["null", "pipe", "null"], onEvent)
    let c3 = match p3 {{
        Success {{ value: h }} => {{
            let st = awaitProcess(h)
            cleanupProcess(h)
            st
        }}
        Error {{ message: _ }} => -1
    }}
    let bad = match spawnArgv("echo", ["x"], "", ["pipe", "null", "null"], onEvent) {{
        Success {{ value: h }} => {{
            let _ = awaitProcess(h)
            cleanupProcess(h)
            "unexpected"
        }}
        Error {{ message: _ }} => "bad-mode-refused"
    }}
    let killed = match spawnArgv("sleep", ["30"], "", ["null", "null", "null"], onEvent) {{
        Success {{ value: h }} => {{
            let _ = match killProcess(h) {{ Success => 0 Error {{ message: _ }} => -1 }}
            let st = awaitProcess(h)
            cleanupProcess(h)
            st
        }}
        Error {{ message: _ }} => -999
    }}
    print("SUMMARY:${{c1}},${{excl}},${{c2}},${{c3}},${{bad}},${{killed}}")
}}
"#,
        inp = inp.display(),
        outf = outf.display(),
        errf = errf.display(),
        cwd = cwd.display(),
    )
}

#[test]
fn spawn_argv_exercises_all_stdio_modes_cwd_excl_and_kill() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("osprey-spawn-argv-e2e-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| format!("create temp dir: {e}"))?;
    let canonical_dir = fs::canonicalize(&dir).map_err(|e| format!("canonicalize dir: {e}"))?;

    let input_path = canonical_dir.join("in.txt");
    fs::write(&input_path, "hello-from-stdin\n").map_err(|e| format!("write input file: {e}"))?;

    for memory in ["gc", "arc"] {
        let out_file = canonical_dir.join(format!("out_{memory}.txt"));
        let err_file = canonical_dir.join(format!("err_{memory}.txt"));
        let prog = canonical_dir.join(format!("spawn_argv_{memory}.osp"));
        fs::write(
            &prog,
            spawn_argv_source(&input_path, &out_file, &err_file, &canonical_dir),
        )
        .map_err(|e| format!("write spawnArgv probe: {e}"))?;

        let stdout = run_osprey(&prog, memory)?;
        assert!(
            stdout.contains(&format!("OUT:{}", canonical_dir.display())),
            "{memory}: missing cwd pipe output in:\n{stdout}"
        );
        assert!(
            stdout.contains("SUMMARY:0,refused-excl,0,0,bad-mode-refused,-9"),
            "{memory}: unexpected summary in:\n{stdout}"
        );
        assert_eq!(
            fs::read_to_string(&out_file).map_err(|e| format!("read out file: {e}"))?,
            "hello-from-stdin\n",
            "{memory}: output file must not be truncated by O_EXCL refusal"
        );
        assert_eq!(
            fs::read_to_string(&err_file).map_err(|e| format!("read err file: {e}"))?,
            "err-line\n",
            "{memory}: stderr file content mismatch"
        );
    }

    drop(fs::remove_dir_all(&dir));
    Ok(())
}
