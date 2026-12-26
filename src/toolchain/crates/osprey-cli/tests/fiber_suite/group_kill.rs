//! A runaway program's whole process group ends, and only that group. The
//! harness once sent `kill -9 -1234`, which procps 4.0.4 reads as "signal every
//! process the user owns".
use crate::bounded::{kill_group, run_command, Budget};
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// A shell and the sleeper it starts, in a process group of their own.
fn sleeper_group() -> io::Result<Child> {
    Command::new("sh")
        .args(["-c", "sleep 30 & wait"])
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
}

/// How many processes are in `group`, zombies left out.
fn group_size(group: u32) -> io::Result<usize> {
    let listing = Command::new("ps").args(["-axo", "pgid=,stat="]).output()?;
    let text = String::from_utf8_lossy(&listing.stdout).into_owned();
    let member = |line: &&str| {
        let mut row = line.split_whitespace();
        row.next().and_then(|id| id.parse().ok()) == Some(group)
            && row.next().is_some_and(|state| !state.starts_with('Z'))
    };
    Ok(text.lines().filter(member).count())
}

/// Polls until `group` has `wanted` processes, for at most five seconds.
fn settles_at(group: u32, wanted: usize) -> io::Result<bool> {
    for _ in 0..100 {
        if group_size(group)? == wanted {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(false)
}

/// Two groups run side by side; ending one ends its shell and its sleeper and
/// leaves the other whole. Ending it again, when it is gone, is no error.
#[test]
fn ending_a_group_ends_its_children_and_no_other_group() -> io::Result<()> {
    let (mut ended, mut kept) = (sleeper_group()?, sleeper_group()?);
    let started = settles_at(ended.id(), 2)? && settles_at(kept.id(), 2)?;
    kill_group(ended.id())?;
    let status = ended.wait()?;
    let gone = settles_at(ended.id(), 0)?;
    let others = group_size(kept.id())?;
    let again = kill_group(ended.id());
    kill_group(kept.id())?;
    let _ = kept.wait()?;
    assert!(started, "both groups hold a shell and a sleeper");
    assert_eq!(status.code(), None, "the shell died by a signal");
    assert!(gone, "the sleeper died with its shell");
    assert_eq!(others, 2, "the other group kept its shell and sleeper");
    assert!(again.is_ok(), "ending a group that is gone: {again:?}");
    Ok(())
}

/// A program past its deadline is stopped at the deadline, with its children,
/// and what it printed before is kept.
#[test]
fn a_program_past_its_deadline_is_stopped_with_its_children() -> io::Result<()> {
    let mut command = Command::new("sh");
    let _ = command.args(["-c", "echo $$; sleep 30 & wait"]);
    let budget = Budget {
        memory_mb: 512,
        deadline: Duration::from_millis(500),
    };
    let run = run_command(command, "group_kill_deadline", budget)?;
    let group = run.stdout.trim().parse::<u32>();
    assert!(run.stopped.is_some(), "{}", run.summary());
    assert_eq!(run.code, None, "{}", run.summary());
    assert!(run.elapsed < Duration::from_secs(20), "{}", run.summary());
    assert!(settles_at(group.map_err(io::Error::other)?, 0)?);
    Ok(())
}
