//! Every process an Osprey program starts ends with that program, however the
//! program was ended, SIGKILL included, and so does a descendant that left
//! the group for a session of its own. [BUILTIN-PROCESS-ORPHANS] (#770)
//! [BUILTIN-PROCESS-TREE] (#787)

use crate::testkit;

use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a case waits for the program's shell to report both pids.
const START_BUDGET: Duration = Duration::from_secs(60);
/// The issue's bound: no child or grandchild remains one second after the kill.
const REAP_BUDGET: Duration = Duration::from_secs(1);
/// How often a case polls the pid file and the process table.
const POLL: Duration = Duration::from_millis(10);

/// [BUILTIN-PROCESS-TREE] Exercise both ways to leave the shell's group.
const SLEEPERS: [&str; 3] = ["group", "session", "setpgid"];

#[derive(Clone, Copy)]
enum End {
    Signal(&'static str),
    Kill,
    Cleanup,
}

/// [BUILTIN-PROCESS-ORPHANS] [BUILTIN-PROCESS-TREE] A program that started a
/// shell, which started a sleeper in its group or in a new session, is killed
/// by every signal a runner or a user sends, under both memory backends and
/// through all three process builtins. The shell and the sleeper must both be gone
/// within one second. Every case names the process that outlived its parent.
#[test]
fn children_die_with_their_killed_parent() -> io::Result<()> {
    let mut wrong = Vec::new();
    for flavor in ["osp", "ospml"] {
        for builtin in ["spawnProcess", "spawnArgv", "runArgv"] {
            let sleepers: &[&str] = if flavor == "ospml" {
                &["session", "setpgid"]
            } else {
                &SLEEPERS
            };
            let signals: &[&str] = if flavor == "ospml" {
                &["KILL"]
            } else {
                &["KILL", "TERM"]
            };
            for &sleeper in sleepers {
                for memory in ["gc", "arc"] {
                    for &signal in signals {
                        let case = format!("{flavor}_{builtin}_{sleeper}_{memory}_{signal}");
                        let source = program(flavor, builtin, sleeper);
                        if let Some(fault) =
                            orphan_case(&case, flavor, &source, memory, End::Signal(signal))?
                        {
                            wrong.push(format!("{case}: {fault}"));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// [BUILTIN-PROCESS-TREE] Kill and live cleanup must each end both
/// descendants. [BUILTIN-PROCESS-STATUS] Check the handle after each action.
#[test]
fn kill_process_ends_descendants_in_new_sessions() -> io::Result<()> {
    let mut wrong = Vec::new();
    for flavor in ["osp", "ospml"] {
        for sleeper in SLEEPERS {
            for memory in ["gc", "arc"] {
                for (action, end) in [("kill", End::Kill), ("cleanup", End::Cleanup)] {
                    let case = format!("{flavor}_{action}_{sleeper}_{memory}");
                    let source = killing_program(flavor, sleeper, end);
                    if let Some(fault) = orphan_case(&case, flavor, &source, memory, end)? {
                        wrong.push(format!("{case}: {fault}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// Publish a complete PID file only after the sleeper has left the group.
fn script(sleeper: &str) -> String {
    let setup = match sleeper {
        // The controller must wait even when the new session is slow to report.
        "session" => "POSIX::setsid() >= 0 or die; select(undef, undef, undef, 0.3);",
        "setpgid" => "POSIX::setpgid(0,0) == 0 or die;",
        _ => "",
    };
    format!(
        "perl -MPOSIX -e '{setup} my $path = shift; print getppid(), chr(32), $$; \
         close STDOUT or die; rename($path . q(.pending), $path) or die; exec @ARGV' \
         'PIDS' sleep 600 > 'PIDS.pending' & wait"
    )
}

/// Wait for the sleeper, then end the live shell through the selected API.
fn killing_program(flavor: &str, sleeper: &str, end: End) -> String {
    let script = script(sleeper);
    if flavor == "ospml" {
        let action = match end {
            End::Cleanup => {
                "cleanupProcess shell\n            print \"cleanup await=${awaitProcess shell}\""
            }
            _ => "ended = match killProcess shell\n                Success _ => \"ok\"\n                Error e => e\n            print \"kill=${ended} await=${awaitProcess shell}\"\n            cleanupProcess shell",
        };
        return format!(
            "onEvent (_pid, kind, data) = print \"${{kind}}=${{data}}\"\nwaitFor shell = match readFile \"PIDS\"\n    Success _ => shell\n    Error _ =>\n        sleep 10\n        waitFor shell\nmain () =\n    match spawnProcess (\"{script}\", onEvent)\n        Success value =>\n            shell = waitFor value\n            sleep 20\n            {action}\n        Error message => print message\n"
        );
    }
    let action = match end {
        End::Cleanup => "cleanupProcess(shell)\n    print(\"cleanup await=${awaitProcess(shell)}\")",
        _ => "let ended = match killProcess(shell) {\n      Success { value: _ } => \"ok\"\n      Error { message: e } => e\n    }\n    print(\"kill=${ended} await=${awaitProcess(shell)}\")\n    cleanupProcess(shell)",
    };
    format!(
        "fn onEvent(_pid, kind, data) = print(\"${{kind}}=${{data}}\")\nfn waitFor(shell) = match readFile(\"PIDS\") {{\n  Success {{ value: _ }} => shell\n  Error {{ message: _ }} => {{\n    sleep(10)\n    waitFor(shell)\n  }}\n}}\nmatch spawnProcess(\"{script}\", onEvent) {{\n  Success {{ value }} => {{\n    let shell = waitFor(value)\n    sleep(20)\n    {action}\n  }}\n  Error {{ message: message }} => print(message)\n}}\n"
    )
}

/// The program for one case: the shell blocks on its sleeper for good.
fn program(flavor: &str, builtin: &str, sleeper: &str) -> String {
    let script = script(sleeper);
    if flavor == "ospml" {
        return match builtin {
            "spawnProcess" => format!(
                "onEvent (_pid, _kind, _data) = print \"\"\nmain () = match spawnProcess (\"{script}\", onEvent)\n    Success value => print \"${{awaitProcess value}}\"\n    Error message => print message\n"
            ),
            "spawnArgv" => format!(
                "onEvent (_pid, _kind, _data) = print \"\"\nmain () = match spawnArgv (\"sh\", [\"-c\", \"{script}\"], \"\", [\"null\", \"pipe\", \"pipe\"], onEvent)\n    Success value => print \"${{awaitProcess value}}\"\n    Error message => print message\n"
            ),
            _ => format!(
                "main () = match runArgv (\"sh\", [\"-c\", \"{script}\"], \"\")\n    Success value => print \"${{value}}\"\n    Error message => print message\n"
            ),
        };
    }
    match builtin {
        "spawnProcess" => format!(
            "fn onEvent(_pid, _kind, _data) = print(\"\")\nmatch spawnProcess(\"{script}\", onEvent) {{\n  Success {{ value }} => print(\"${{awaitProcess(value)}}\")\n  Error {{ message: message }} => print(message)\n}}\n"
        ),
        // [BUILTIN-PROCESS-SPAWN-ARGV] argv, no shell, file stdio, same events.
        "spawnArgv" => format!(
            "fn onEvent(_pid, _kind, _data) = print(\"\")\nmatch spawnArgv(\"sh\", [\"-c\", \"{script}\"], \"\", [\"null\", \"pipe\", \"pipe\"], onEvent) {{\n  Success {{ value }} => print(\"${{awaitProcess(value)}}\")\n  Error {{ message: message }} => print(message)\n}}\n"
        ),
        _ => format!(
            "match runArgv(\"sh\", [\"-c\", \"{script}\"], \"\") {{\n  Success {{ value }} => print(\"${{value}}\")\n  Error {{ message: message }} => print(message)\n}}\n"
        ),
    }
}

/// Compile and run one tree and check the program's exact output.
fn orphan_case(
    case: &str,
    flavor: &str,
    program: &str,
    memory: &str,
    end: End,
) -> io::Result<Option<String>> {
    let dir = testkit::scratch_dir(&format!("orphans_{case}"))?;
    let (source, exe, pids) = (
        dir.join(format!("case.{flavor}")),
        dir.join("case.out"),
        dir.join("pids"),
    );
    std::fs::write(
        &source,
        program.replace("PIDS", &pids.display().to_string()),
    )?;
    let built = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&source)
        .args(["--compile", "--quiet", &format!("--memory={memory}"), "-o"])
        .arg(&exe)
        .output()?;
    if !built.status.success() {
        drop(std::fs::remove_dir_all(&dir));
        return Ok(Some(format!(
            "did not compile: {}",
            String::from_utf8_lossy(&built.stderr)
        )));
    }
    // Reset SIGHUP to default before exec so test harnesses that ignore SIGHUP
    // still exercise the POSIX orphaned-group SIGHUP+SIGCONT race (#787).
    let mut parent = Command::new("perl")
        .args(["-e", "$SIG{HUP} = 'DEFAULT'; exec @ARGV"])
        .arg(&exe)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(dir.join("stdout"))?)
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let fault = kill_and_watch(&mut parent, &pids, end);
    cleanup(&mut parent, &pids, &dir);
    fault
}

/// Waits for the shell to report both pids, signals only the parent (or lets
/// it end by itself), then requires both pids gone within `REAP_BUDGET`.
fn kill_and_watch(parent: &mut Child, pids: &Path, end: End) -> io::Result<Option<String>> {
    if !poll(|| descendants(pids).len() == 2, START_BUDGET) {
        return Ok(Some("the shell never reported its pids".to_string()));
    }
    if let End::Signal(signal) = end {
        drop(
            Command::new("kill")
                .arg(format!("-{signal}"))
                .arg(parent.id().to_string())
                .output()?,
        );
    }
    let status = parent.wait()?;
    let expected = match end {
        End::Signal(_) => None,
        End::Kill => Some("3=-9\nkill=ok await=-9\n"),
        End::Cleanup => Some("3=-9\ncleanup await=-1\n"),
    };
    if let Some(expected) = expected {
        let actual = std::fs::read_to_string(pids.with_file_name("stdout"))?;
        if !status.success() || actual != expected {
            return Ok(Some(format!(
                "{status}: expected {expected:?}, got {actual:?}"
            )));
        }
    }
    let survivors = || {
        descendants(pids)
            .into_iter()
            .filter(|pid| alive(*pid))
            .collect::<Vec<_>>()
    };
    if poll(|| survivors().is_empty(), REAP_BUDGET) {
        return Ok(None);
    }
    Ok(Some(format!(
        "still running a second after the parent died: {:?}",
        survivors()
    )))
}

/// The shell's and the sleeper's pids, once the shell has written both.
fn descendants(pids: &Path) -> Vec<u32> {
    std::fs::read_to_string(pids)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect()
}

/// Whether `pid` is a live process; a zombie waiting for its reaper is not.
fn alive(pid: u32) -> bool {
    match Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
    {
        Ok(run) => {
            let stat = String::from_utf8_lossy(&run.stdout);
            run.status.success() && !stat.trim().is_empty() && !stat.trim().starts_with('Z')
        }
        Err(_) => true, // cannot probe: count it as alive and keep waiting
    }
}

/// Whether `just` turns true within `budget`, polled every `POLL`.
fn poll(mut just: impl FnMut() -> bool, budget: Duration) -> bool {
    let deadline = Instant::now() + budget;
    while Instant::now() < deadline {
        if just() {
            return true;
        }
        std::thread::sleep(POLL);
    }
    false
}

/// Ends the parent's group and both descendants whatever happened above, so
/// no sleeper outlives the test, then removes the case's files.
fn cleanup(parent: &mut Child, pids: &Path, dir: &Path) {
    drop(
        Command::new("kill")
            .args(["-9", &format!("-{}", parent.id())])
            .output(),
    );
    for pid in descendants(pids) {
        drop(Command::new("kill").args(["-9", &pid.to_string()]).output());
    }
    drop(parent.wait());
    drop(std::fs::remove_dir_all(dir));
}
