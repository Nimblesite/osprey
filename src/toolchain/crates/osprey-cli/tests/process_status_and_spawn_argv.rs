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

// [BUILTIN-PROCESS-STATUS] Use the same commands across all three APIs and
// compare the callback payload as well as the returned status.
const STATUS_PROBE_SOURCE: &str = r#"
fn onEvent(_pid, kind, data) = print("event=${kind},${data}")

fn probeSpawn(argv: bool, cmd: string) -> string = {
    let started = match argv {
        true => spawnArgv("sh", ["-c", cmd], "", ["null", "pipe", "pipe"], onEvent)
        false => spawnProcess(cmd, onEvent)
    }
    match started {
        Success { value: h } => {
            let code = awaitProcess(h)
            cleanupProcess(h)
            "${code}|${awaitProcess(h)}"
        }
        Error { message: m } => m
    }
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
        "${h}|${st}|${sig}|${deadSt}|${deadSig}"
    }
    Error { message: m } => "spawnerr:${m}"
}

fn killResult(h: int) = match killProcess(h) {
    Success => "ok"
    Error { message: m } => m
}

fn probeKill() -> string = match spawnProcess("sleep 30", onEvent) {
    Success { value: h } => {
        let first = killResult(h)
        let code = awaitProcess(h)
        let second = killResult(h)
        cleanupProcess(h)
        "${first}|${code}|${second}|${awaitProcess(h)}"
    }
    Error { message: m } => m
}

fn runCase(cmd: string) = {
    print("shell=${probeSpawn(false, cmd)}")
    print("argv=${probeSpawn(true, cmd)}")
    print("run=${probeRun(cmd)}")
}
"#;

const EXIT_CODES: [i32; 6] = [0, 1, 2, 127, 139, 255];
const SIGNALS: [(&str, i32); 7] = [
    ("ILL", 4),
    ("TRAP", 5),
    ("ABRT", 6),
    ("FPE", 8),
    ("KILL", 9),
    ("SEGV", 11),
    ("TERM", 15),
];

fn status_cases() -> impl Iterator<Item = (String, i32, Option<&'static str>)> {
    EXIT_CODES
        .into_iter()
        .map(|n| (format!("exit {n}"), n, None))
        .chain(
            SIGNALS
                .into_iter()
                .map(|(name, n)| (format!("ulimit -c 0; kill -{name} $$"), -n, Some(name))),
        )
}

fn status_program() -> String {
    let mut program = format!("{STATUS_PROBE_SOURCE}\nfn main() = {{\n");
    for (command, _, _) in status_cases() {
        program.push_str("    runCase(\"");
        program.push_str(&command);
        program.push_str("\")\n");
    }
    program.push_str(
        "    print(\"kill=${probeKill()}\")\n    print(\"unknown=${awaitProcess(-100)}\")\n}\n",
    );
    program
}

fn check_status_output(stdout: &str, memory: &str) -> Result<(), String> {
    let mut lines = stdout.lines();
    for (command, code, signal) in status_cases() {
        let event = format!("event=3,{code}");
        for api in ["shell", "argv"] {
            assert_eq!(
                lines.next(),
                Some(event.as_str()),
                "{memory} {api} {command}"
            );
            assert_eq!(
                lines.next(),
                Some(format!("{api}={code}|-1").as_str()),
                "{memory} {command}"
            );
        }
        check_run_status(lines.next().unwrap_or_default(), code, signal)?;
    }
    assert_eq!(
        lines.collect::<Vec<_>>(),
        ["event=3,-9", "kill=ok|-9|ok|-1", "unknown=-1"],
        "{memory}"
    );
    Ok(())
}

fn check_run_status(line: &str, code: i32, signal: Option<&str>) -> Result<(), String> {
    let (handle, observed) = line
        .strip_prefix("run=")
        .and_then(|line| line.split_once('|'))
        .ok_or_else(|| format!("missing run handle or result: {line:?}"))?;
    let id = handle
        .parse::<u64>()
        .map_err(|e| format!("invalid handle {handle:?}: {e}"))?;
    let expected = if let Some(name) = signal {
        let n = -code;
        format!("err:runStatus: process {id}: ended by signal {n} (SIG{name})|{n}|dead|dead")
    } else {
        format!("ok:{code}|0|dead|dead")
    };
    assert_eq!(observed, expected);
    Ok(())
}

#[test]
fn termination_status_distinguishes_exit_codes_signals_and_kill_process() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("osprey-proc-status-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| format!("create temp dir: {e}"))?;
    let prog = dir.join("status_probe.osp");
    fs::write(&prog, status_program()).map_err(|e| format!("write status probe: {e}"))?;
    for memory in ["gc", "arc"] {
        check_status_output(&run_osprey(&prog, memory)?, memory)?;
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
