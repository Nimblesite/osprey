//! A program never outlives the compiler that runs it, however that compiler was
//! killed. [RUN-PARENT-DEATH]

use crate::testkit;

use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a case waits for the compiled program to prove it is running.
const START_BUDGET: Duration = Duration::from_secs(60);
/// How long a case waits for the program to end once its runner was killed.
const REAP_BUDGET: Duration = Duration::from_secs(5);
/// How often a case polls the marker file and the program pid.
const POLL: Duration = Duration::from_millis(50);

/// [RUN-PARENT-DEATH] Killing `osprey --run` ends the program it started, on
/// every kill route a test runner uses: an orphaned runaway is what took the
/// machine down. The program proves it runs by touching a marker file, then
/// sleeps far past every budget; whatever killed the osprey runner, the runner
/// may not die alone. Every case names the sleeper that outlived it.
#[test]
fn killing_the_runner_ends_the_program() -> io::Result<()> {
    let mut wrong = Vec::new();
    for memory in ["gc", "arc"] {
        for signal in ["KILL", "TERM", "INT", "HUP"] {
            let case = format!("{memory}_{signal}");
            if let Some(fault) = kill_case(&case, memory, signal)? {
                wrong.push(format!("{memory}/{signal}: {fault}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

/// One backend/signal case: why it failed, or `None` when the program ended
/// because its runner did.
fn kill_case(case: &str, memory: &str, signal: &str) -> io::Result<Option<String>> {
    let dir = testkit::scratch_dir(&format!("kill_{case}"))?;
    let osp = dir.join("case.osp");
    let marker = dir.join("case.marker");
    write_case_files(&osp, &marker)?;
    let mut child = spawn_runner(&osp, memory)?;
    let runner = child.id();
    let (program, fault) = if poll(
        || marker.exists() && program_pid(runner).is_some(),
        START_BUDGET,
    ) {
        case_fault(signal, runner, &mut child)?
    } else {
        (None, Some("the program never started".to_string()))
    };
    cleanup(&mut child, runner, program, &dir);
    Ok(fault)
}

/// After the marker proved the program runs: find its pid, signal only the
/// runner, and require the program pid to be gone within `REAP_BUDGET`. Returns
/// the program pid for cleanup, plus why the case failed, if it did.
fn case_fault(
    signal: &str,
    runner: u32,
    child: &mut Child,
) -> io::Result<(Option<u32>, Option<String>)> {
    let Some(pid) = program_pid(runner) else {
        return Ok((
            None,
            Some("the program pid was not uniquely identifiable".to_string()),
        ));
    };
    signal_runner(signal, runner)?;
    if !poll(|| matches!(child.try_wait(), Ok(Some(_))), REAP_BUDGET) {
        return Ok((
            Some(pid),
            Some("the runner did not exit after receiving the signal".to_string()),
        ));
    }
    let gone = || match Command::new("kill").arg("-0").arg(pid.to_string()).output() {
        Ok(run) => !run.status.success(),
        Err(_) => false, // cannot probe: treat the program as alive and keep waiting
    };
    let fault = (!poll(gone, REAP_BUDGET)).then(|| "the program outlived its runner".to_string());
    Ok((Some(pid), fault))
}

/// Writes the sleeper program — touch `marker`, then sleep far past every
/// budget — after clearing any stale marker from an earlier identical case.
fn write_case_files(file: &Path, marker: &Path) -> io::Result<()> {
    drop(std::fs::remove_file(marker));
    std::fs::write(
        file,
        format!(
            "match writeFile(\"{}\", \"up\") {{\n  Success {{ value }} => sleep(600000)\n  Error {{ message: message }} => print(message)\n}}\n",
            marker.display()
        ),
    )
}

/// Spawns `osprey <file> --run --quiet --memory=<memory>` with every stream
/// null, leading its own process group so cleanup can end the whole group.
fn spawn_runner(file: &Path, memory: &str) -> io::Result<Child> {
    Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(file)
        .arg("--run")
        .arg("--quiet")
        .arg(format!("--memory={memory}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

/// The one live (non-zombie) process whose parent is `runner` — the compiled program, when unique.
fn program_pid(runner: u32) -> Option<u32> {
    let listing = Command::new("ps")
        .args(["-axo", "pid=,ppid=,stat="])
        .output()
        .ok()?;
    let pids: Vec<u32> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let pid = cols.next()?.parse::<u32>().ok()?;
            let parent = cols.next()?.parse::<u32>().ok()?;
            let stat = cols.next()?;
            (parent == runner && !stat.starts_with('Z')).then_some(pid)
        })
        .collect();
    match pids.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// Delivers `signal` to the osprey runner only; its exit status is beside the
/// point, so only a failure to run `kill` propagates.
fn signal_runner(signal: &str, runner: u32) -> io::Result<()> {
    drop(
        Command::new("kill")
            .arg(format!("-{signal}"))
            .arg(runner.to_string())
            .output()?,
    );
    Ok(())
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

/// Ends the runner's whole process group and the program pid when known, then
/// removes the case's files and reaps the runner — whatever happened above, so
/// no sleeper can outlive the test itself.
fn cleanup(child: &mut Child, runner: u32, program: Option<u32>, dir: &Path) {
    drop(
        Command::new("kill")
            .args(["-9", &format!("-{runner}")])
            .output(),
    );
    if let Some(pid) = program {
        drop(Command::new("kill").args(["-9", &pid.to_string()]).output());
    }
    drop(std::fs::remove_dir_all(dir));
    drop(child.wait());
}

/// Runs a program that leaves a marker and prints `ran`, under a compiler told
/// that `runner` started it. Returns whether the marker appeared, the exit code
/// and what the compiler wrote to standard error.
fn named_run(case: &str, runner: u32) -> io::Result<(bool, Option<i32>, String)> {
    let dir = testkit::scratch_dir(&format!("named_{case}"))?;
    let osp = dir.join("case.osp");
    let marker = dir.join("case.marker");
    std::fs::write(
        &osp,
        format!(
            "match writeFile(\"{}\", \"up\") {{\n  Success {{ value }} => print(\"ran\")\n  Error {{ message: message }} => print(message)\n}}\n",
            marker.display()
        ),
    )?;
    let run = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&osp)
        .args(["--run", "--quiet"])
        .env("OSPREY_RUN_PARENT", runner.to_string())
        .stdin(Stdio::null())
        .output()?;
    let ran = marker.exists();
    drop(std::fs::remove_dir_all(&dir));
    Ok((
        ran,
        run.status.code(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    ))
}

/// [RUN-PARENT-DEATH] A compiler whose named runner is already gone starts no
/// program: a runner killed while its compiler was still building left that
/// compiler to run the program with nothing watching it. A runner that is alive
/// is no reason to refuse, whether it is the compiler's parent or a process
/// further up that the name was inherited from.
#[test]
fn a_compiler_whose_runner_is_gone_starts_no_program() -> io::Result<()> {
    let mut finished = Command::new("true").spawn()?;
    let dead = finished.id();
    let _ = finished.wait()?;
    let (ran, code, stderr) = named_run("dead", dead)?;
    assert!(!ran, "the program ran under a dead runner: {stderr}");
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains("OSPREY_RUN_PARENT") && stderr.contains(&dead.to_string()),
        "{stderr}"
    );
    let parent = named_run("parent", std::process::id())?;
    assert_eq!((parent.0, parent.1), (true, Some(0)), "{}", parent.2);
    let inherited = named_run("inherited", std::os::unix::process::parent_id())?;
    assert_eq!(
        (inherited.0, inherited.1),
        (true, Some(0)),
        "{}",
        inherited.2
    );
    Ok(())
}

/// [RUN-PARENT-DEATH] A killed runner nobody has reaped yet is a zombie: it
/// still has a process id, but it runs nothing. Neither a compiler nor a
/// compiled program may take it for a live one.
#[test]
fn an_unreaped_runner_counts_as_gone() -> io::Result<()> {
    let mut runner = Command::new("sleep").arg("600").spawn()?;
    let pid = runner.id();
    runner.kill()?;
    let (ran, code, stderr) = named_run("zombie", pid)?;
    let program = orphaned_program(pid)?;
    let _ = runner.wait()?;
    assert!(!ran, "the program ran under an unreaped runner: {stderr}");
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains(&pid.to_string()), "{stderr}");
    assert_eq!(program, (Some(1), String::new()), "the program ran on");
    Ok(())
}

/// Builds a program that prints `ran` and starts it as if `runner` had, with
/// this test as its real parent. Returns its exit code and output.
fn orphaned_program(runner: u32) -> io::Result<(Option<i32>, String)> {
    let dir = testkit::scratch_dir("orphaned_program")?;
    let (source, exe) = (dir.join("case.osp"), dir.join("case.out"));
    std::fs::write(&source, "print(\"ran\")\n")?;
    let built = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&source)
        .args(["--compile", "--quiet", "-o"])
        .arg(&exe)
        .output()?;
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&exe)
        .env("OSPREY_RUN_PARENT", runner.to_string())
        .output()?;
    drop(std::fs::remove_dir_all(&dir));
    Ok((
        run.status.code(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
    ))
}

// [BUILTIN-PROCESS-SPAWN-ARGV] Issue #786's capture repro. Python returns
// only after starting the sleeper in a new session with its pipes inherited.
const DETACHED_WRITER: &str = r#"
import subprocess, sys
p = subprocess.Popen(["sleep", "30"], start_new_session=True)
with open(sys.argv[1], "w") as pid_file:
    pid_file.write(str(p.pid))
"#;

const CAPTURE_DETACHED_WRITER: &str = r#"
main () =
    match runArgv("python3", ["detach.py", "sleeper.pid"], "")
        Success h =>
            rc = runStatus h ?: -1
            match runFree h
                _ =>
                    print "returned rc=${rc}"
                    0
        Error e =>
            print "err=${e}"
            1
"#;

fn build_detached_capture(dir: &Path, memory: &str) -> io::Result<()> {
    std::fs::write(dir.join("detach.py"), DETACHED_WRITER)?;
    std::fs::write(dir.join("capture.ospml"), CAPTURE_DETACHED_WRITER)?;
    let compile = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(dir)
        .args([
            "capture.ospml",
            "--compile",
            "--no-warnings",
            "-o",
            "capture",
        ])
        .arg(format!("--memory={memory}"))
        .output()?;
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    Ok(())
}

fn reap_sleeper(dir: &Path) -> io::Result<()> {
    let pid = std::fs::read_to_string(dir.join("sleeper.pid"))?;
    let pid: u32 = pid.trim().parse().map_err(io::Error::other)?;
    if pid > 1 {
        drop(
            Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .output(),
        );
    }
    Ok(())
}

#[test]
fn run_argv_returns_even_while_a_detached_child_holds_capture_pipes() -> io::Result<()> {
    for memory in ["gc", "arc"] {
        let tag = format!("capture_detached_{}_{}", memory, std::process::id());
        let dir = testkit::scratch_dir(&tag)?;
        build_detached_capture(&dir, memory)?;
        let mut run = Command::new(dir.join("capture"));
        let _ = run.current_dir(&dir);
        let budget = super::bounded::Budget {
            memory_mb: 256,
            deadline: Duration::from_secs(3),
        };
        let observed = super::bounded::run_command(run, &tag, budget);
        let sleeper = reap_sleeper(&dir);
        drop(std::fs::remove_dir_all(&dir));
        let observed = observed?;
        assert_eq!(
            (
                observed.stopped.as_deref(),
                observed.code,
                observed.stdout.as_str()
            ),
            (None, Some(0), "returned rc=0\n"),
            "{memory}: {}\n{}",
            observed.summary(),
            observed.stderr
        );
        sleeper?;
    }
    Ok(())
}
