//! Every process an Osprey program starts ends with that program, however the
//! program was ended, SIGKILL included. [BUILTIN-PROCESS-ORPHANS] (#770)

#[path = "../../../testkit.rs"]
mod testkit;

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
const POLL: Duration = Duration::from_millis(25);

/// [BUILTIN-PROCESS-ORPHANS] A program that started a shell, which started a
/// sleeper, is killed by every signal a runner or a user sends, under both
/// memory backends and through both process builtins. The shell and the
/// sleeper must both be gone within one second. Every case names the process
/// that outlived its parent.
#[test]
fn children_die_with_their_killed_parent() -> io::Result<()> {
    let mut wrong = Vec::new();
    for builtin in ["spawnProcess", "runArgv"] {
        for memory in ["gc", "arc"] {
            for signal in ["KILL", "TERM"] {
                let case = format!("{builtin}_{memory}_{signal}");
                if let Some(fault) = orphan_case(&case, builtin, memory, signal)? {
                    wrong.push(format!("{case}: {fault}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// The program for one case: its shell writes "<shell pid> <sleeper pid>" to
/// `pids`, then waits on the sleeper, so the parent blocks for good.
fn program(builtin: &str, pids: &Path) -> String {
    let script = format!("sleep 600 & echo $$ $! > {}; wait", pids.display());
    match builtin {
        "spawnProcess" => format!(
            "fn onEvent(_pid, _kind, _data) = print(\"\")\nmatch spawnProcess(\"{script}\", onEvent) {{\n  Success {{ value }} => print(\"${{awaitProcess(value)}}\")\n  Error {{ message: message }} => print(message)\n}}\n"
        ),
        _ => format!(
            "match runArgv(\"sh\", [\"-c\", \"{script}\"], \"\") {{\n  Success {{ value }} => print(\"${{value}}\")\n  Error {{ message: message }} => print(message)\n}}\n"
        ),
    }
}

/// One case: why it failed, or `None` when both descendants ended with the program.
fn orphan_case(
    case: &str,
    builtin: &str,
    memory: &str,
    signal: &str,
) -> io::Result<Option<String>> {
    let dir = testkit::scratch_dir(&format!("orphans_{case}"))?;
    let (source, exe, pids) = (dir.join("case.osp"), dir.join("case.out"), dir.join("pids"));
    std::fs::write(&source, program(builtin, &pids))?;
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
    let mut parent = Command::new(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let fault = kill_and_watch(&mut parent, &pids, signal)?;
    cleanup(&mut parent, &pids, &dir);
    Ok(fault)
}

/// Waits for the shell to report both pids, signals only the parent, then
/// requires both pids gone within `REAP_BUDGET`.
fn kill_and_watch(parent: &mut Child, pids: &Path, signal: &str) -> io::Result<Option<String>> {
    if !poll(|| descendants(pids).len() == 2, START_BUDGET) {
        return Ok(Some("the shell never reported its pids".to_string()));
    }
    drop(
        Command::new("kill")
            .arg(format!("-{signal}"))
            .arg(parent.id().to_string())
            .output()?,
    );
    drop(parent.wait());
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
