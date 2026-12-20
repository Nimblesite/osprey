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
        assert_eq!(
            stdout
                .lines()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>(),
            [
                format!("OUT:{}", canonical_dir.display()),
                "SUMMARY:0,refused-excl,0,0,bad-mode-refused,-9".to_owned(),
            ],
            "{memory}"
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

// [BUILTIN-PROCESS-SPAWN-ARGV] Every legal combination independently directs
// stdin, stdout and stderr. Pipe callbacks may split bytes across chunks.
const STDIO_PROBE_SOURCE: &str = r#"
fn event(_pid, kind, data) = print("${kind}=${data}")

fn probe(cwd: string, modes: List<string>) = match spawnArgv(
    "sh", ["-c", "cat; printf OUT; printf ERR >&2"], cwd, modes, event
) {
    Success { value: h } => {
        let code = awaitProcess(h)
        cleanupProcess(h)
        print("status=${code}")
    }
    Error { message: m } => print("ERROR=${m}")
}
"#;

const STDIO_ML_SOURCE: &str = r#"
event (_pid, kind, data) = print "${kind}=${data}"

probe (cwd, modes) =
    match spawnArgv ("sh", ["-c", "cat; printf OUT; printf ERR >&2"], cwd, modes, event)
        Success h =>
            code = awaitProcess h
            cleanupProcess h
            print "status=${code}"
        Error m => print "ERROR=${m}"

main () =
"#;

const STDIN_MODES: [&str; 2] = ["null", "<input"];
const STDOUT_MODES: [&str; 3] = ["null", "pipe", ">out"];
const STDERR_MODES: [&str; 3] = ["null", "pipe", ">err"];

fn stream_cases() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    STDIN_MODES.into_iter().flat_map(|input| {
        STDOUT_MODES.into_iter().flat_map(move |output| {
            STDERR_MODES
                .into_iter()
                .map(move |error| (input, output, error))
        })
    })
}

fn stream_arg(mode: &str, dir: &Path, suffix: &str) -> String {
    match mode.strip_prefix(['<', '>']) {
        Some(file) => {
            let prefix = if mode.starts_with('<') { '<' } else { '>' };
            format!("{prefix}{}{suffix}", dir.join(file).display())
        }
        None => mode.to_owned(),
    }
}

fn stream_program(cwd: &Path, flavor: &str) -> String {
    use std::fmt::Write as _;
    let ml = flavor == "ospml";
    let mut source = if ml {
        STDIO_ML_SOURCE.to_owned()
    } else {
        format!("{STDIO_PROBE_SOURCE}\nfn main() = {{\n")
    };
    for (i, (input, output, error)) in stream_cases().enumerate() {
        let suffix = i.to_string();
        let input = stream_arg(input, cwd, "");
        let out = stream_arg(output, cwd, &suffix);
        let err = stream_arg(error, cwd, &suffix);
        let (apply, print) = if ml {
            ("probe ", "print ")
        } else {
            ("probe", "print(")
        };
        let print_end = if ml { "" } else { ")" };
        let _written = writeln!(
            source,
            "    {print}\"case={i}\"{print_end}\n    {apply}(\"{}\", [\"{input}\", \"{out}\", \"{err}\"])",
            cwd.display()
        );
    }
    if !ml {
        source.push_str("}\n");
    }
    source
}

fn check_stream(
    output: &str,
    mode: &str,
    kind: &str,
    bytes: &str,
    path: &Path,
) -> Result<(), String> {
    let observed: String = output
        .lines()
        .filter_map(|line| line.strip_prefix(kind))
        .collect();
    let expected = if mode == "pipe" { bytes } else { "" };
    assert_eq!(observed, expected, "{} {mode} callback", path.display());
    if mode.starts_with('>') {
        assert_eq!(
            fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
            bytes
        );
    } else {
        assert!(!path.exists(), "{} unexpectedly created", path.display());
    }
    Ok(())
}

fn check_stream_cases(stdout: &str, dir: &Path) -> Result<(), String> {
    let mut observed = stdout.split("case=");
    assert_eq!(observed.next(), Some(""));
    for (i, (input, output, error)) in stream_cases().enumerate() {
        let case = observed.next().ok_or_else(|| format!("missing case {i}"))?;
        let body = case
            .strip_prefix(&format!("{i}\n"))
            .ok_or_else(|| format!("expected case {i}: {case}"))?;
        let payload = body
            .strip_suffix("3=0\nstatus=0\n")
            .ok_or_else(|| format!("case {i} did not exit cleanly: {body}"))?;
        assert!(
            payload
                .lines()
                .all(|line| line.starts_with("1=") || line.starts_with("2=")),
            "case {i}: {payload}"
        );
        check_stream(
            payload,
            output,
            "1=",
            if input == "<input" { "INOUT" } else { "OUT" },
            &dir.join(format!("out{i}")),
        )?;
        check_stream(payload, error, "2=", "ERR", &dir.join(format!("err{i}")))?;
    }
    assert_eq!(observed.next(), None);
    Ok(())
}

#[test]
fn spawn_argv_checks_all_eighteen_stream_combinations() -> Result<(), String> {
    for flavor in ["osp", "ospml"] {
        check_stream_flavor(flavor)?;
    }
    Ok(())
}

fn check_stream_flavor(flavor: &str) -> Result<(), String> {
    for memory in ["gc", "arc"] {
        let dir =
            std::env::temp_dir().join(format!("osprey-argv-modes-{memory}-{}", std::process::id()));
        drop(fs::remove_dir_all(&dir));
        fs::create_dir(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        let result = (|| {
            let probe = dir.join(format!("modes.{flavor}"));
            fs::write(dir.join("input"), "IN").map_err(|e| format!("write input: {e}"))?;
            fs::write(&probe, stream_program(&dir, flavor))
                .map_err(|e| format!("write probe: {e}"))?;
            check_stream_cases(&run_osprey(&probe, memory)?, &dir)
        })();
        drop(fs::remove_dir_all(&dir));
        result?;
    }
    Ok(())
}
