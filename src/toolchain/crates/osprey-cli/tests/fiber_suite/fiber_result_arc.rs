//! Focused ownership regressions for values crossing a fiber or channel
//! boundary.
//!
//! Every case here reads the same oracle: the ARC exit census on stderr. That
//! is deliberate. An ownership defect changes NOTHING a program prints — the
//! value is still there, still correct, still formatted the same — so no
//! assertion over output can see it, and a golden cannot either. Only the
//! count of objects still alive when the process ends can.

use super::repo_root;
use repo_root::repo_root;

use std::io::{self, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Long enough that a loaded machine cannot trip it, short enough that a
/// regression reports in seconds. Every failure this file hunts lives in
/// `send`/`recv`, and BOTH of those block by design: a defect that loses a
/// queued value or refuses a valid handle parks the child on a condition
/// nothing will signal. An unbounded wait turns that into a test binary that
/// never returns and a CI job that dies on its wall clock with no failing test
/// named — which reads as flaky infrastructure, not as the regression it is.
const RUN_BUDGET: Duration = Duration::from_mins(1);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// A pipe being copied into a shared buffer on its own thread, so a child that
/// fills a pipe while the poll loop waits cannot deadlock the two together.
struct Drain {
    reader: std::thread::JoinHandle<()>,
    held: Arc<Mutex<Vec<u8>>>,
}

impl Drain {
    fn start(mut pipe: impl Read + Send + 'static) -> Self {
        let held = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&held);
        let reader = std::thread::spawn(move || {
            let mut buffer = Vec::new();
            if pipe.read_to_end(&mut buffer).is_ok()
                && let Ok(mut sink) = sink.lock()
            {
                *sink = buffer;
            }
        });
        Self { reader, held }
    }

    /// What has arrived so far. Used only for the timeout report, where the
    /// writer is still alive and there is nothing to wait for.
    fn so_far(&self) -> Vec<u8> {
        match self.held.lock() {
            Ok(held) => held.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Everything the pipe carried. Joining is what makes that true: the child
    /// exiting closes its end, so the reader finishes promptly -- and WITHOUT
    /// the join, a test that reads the ARC census can see an empty buffer for a
    /// program that printed one, which reads as a leak that is not there.
    fn finish(self) -> Vec<u8> {
        let Self { reader, held } = self;
        drop(reader.join());

        match held.lock() {
            Ok(held) => held.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

/// Wait for `child` within [`RUN_BUDGET`], killing it if it overruns.
fn wait_bounded(child: &mut Child, out: Drain, err: Drain) -> io::Result<Output> {
    let deadline = Instant::now() + RUN_BUDGET;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Output {
                status,
                stdout: out.finish(),
                stderr: err.finish(),
            });
        }
        if Instant::now() >= deadline {
            child.kill()?;
            let _ = child.wait()?;
            return Err(io::Error::other(format!(
                "the program did not finish within {RUN_BUDGET:?}; it is parked, \
                 not slow. stdout so far:\n{}\nstderr so far:\n{}",
                String::from_utf8_lossy(&out.so_far()),
                String::from_utf8_lossy(&err.so_far())
            )));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn run_arc(source: &str) -> io::Result<Output> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "osprey_fiber_arc_{}_{}.osp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, source)?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(repo_root())
        .arg(&path)
        .args(["--run", "--quiet", "--memory=arc"])
        .env("OSPREY_ARC_DEBUG", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = match child.stdout.take() {
        Some(pipe) => Drain::start(pipe),
        None => return Err(io::Error::other("no stdout pipe")),
    };
    let err = match child.stderr.take() {
        Some(pipe) => Drain::start(pipe),
        None => return Err(io::Error::other("no stderr pipe")),
    };
    let result = wait_bounded(&mut child, out, err);
    drop(std::fs::remove_file(&path));
    result
}

/// Awaited fiber results under ARC, as `(source, stdout)`: an overflow error
/// transferred out of the fiber, and a Result and a string each awaited twice,
/// where both awaits must receive a live value.
const AWAITED: [(&str, &str); 3] = [
    (
        "fn checked(value) = checkedAdd(value, 1)\n\
         let observed = await(spawn checked(9223372036854775807))\n\
         print(toString(observed))\n",
        "Failure({ kind: Overflow })\n",
    ),
    (
        "fn checked(value) = checkedAdd(value, 1)\n\
         let task = spawn checked(41)\n\
         let first = await(task)\nprint(toString(first))\n\
         let second = await(task)\nprint(toString(second))\n",
        "Success(42)\nSuccess(42)\n",
    ),
    (
        "fn greet(value: int) -> string = \"hello ${value}\"\n\
         let task = spawn greet(7)\n\
         let first = await(task)\nprint(first)\n\
         let second = await(task)\nprint(second)\n",
        "hello 7\nhello 7\n",
    ),
];

#[test]
fn awaited_results_are_live_and_released_under_arc() -> io::Result<()> {
    for (source, stdout) in AWAITED {
        assert_arc_clean(source, Some(stdout), "no object may outlive the program")?;
    }
    Ok(())
}

#[test]
fn scalar_return_releases_map_on_nonreading_match_arm_under_arc() -> io::Result<()> {
    let source = r#"
fn conditionalBlock(value) = {
    let scoreMap = { "test1": 84, "test2": 90 }
    let doubled = checkedMul(value, 2)
    match doubled {
        Success { dValue } => match dValue {
            84 => match scoreMap["test1"] {
                Success { sValue } => {
                    let added = checkedAdd(sValue, 10)
                    match added {
                        Success { value } => value
                        Failure { error: message } => 0
                    }
                }
                Failure { error: message } => 0
            }
            _ => 0
        }
        Failure { error: message } => 0
    }
}

test("map branch scalar", fn() => checkAll("map branch scalar", [
    conditionalBlock(10) == 0
]))
"#;

    assert_arc_clean(source, None, "no object may outlive the program")
}

#[test]
fn sibling_match_arm_maps_release_independently_under_arc() -> io::Result<()> {
    let source = r#"
fn siblingOwner(flag) = match flag {
    true => {
        let left = { "left": 1 }
        mapLength(left)
    }
    false => {
        let right = { "right": 2 }
        mapLength(right)
    }
}

test("sibling owners", fn() => checkAll("sibling owners", [
    siblingOwner(true) == 1,
    siblingOwner(false) == 1
]))
"#;

    assert_arc_clean(source, None, "no object may outlive the program")
}

/// Run `source` under ARC and assert it succeeds, prints `stdout` when given,
/// and ends with no live objects; `why` says what a survivor would mean.
fn assert_arc_clean(source: &str, stdout: Option<&str>, why: &str) -> io::Result<()> {
    let output = run_arc(source)?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stderr={stderr}");
    if let Some(expected) = stdout {
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
            expected
        );
    }
    assert!(
        stderr.contains("[osp-arc] exit: 0 live objects"),
        "{why}: {}",
        arc_census(&stderr)
    );
    Ok(())
}

/// The ARC census line, or the whole stderr when it is not there at all.
fn arc_census(stderr: &str) -> &str {
    stderr
        .lines()
        .find(|line| line.starts_with("[osp-arc] exit:"))
        .unwrap_or(stderr)
}

// [CONCURRENCY-CHANNEL] [GC-ARC-PERCEUS] A channel TAKES OWNERSHIP of what it
// is sent: `send` retains the value so the receiver's copy is alive no matter
// what the sender does next. That is a debt, and a program can end without the
// receive that pays it -- a producer that outruns its consumer, a fiber that
// stops early, or simply a queue nobody drained. The channel's own teardown is
// the only thing left that can release it.
#[test]
fn a_value_never_received_is_released_when_its_channel_is_torn_down() -> io::Result<()> {
    // Two sends, one receive: the queue ends the program holding exactly one
    // value, so a teardown that releases nothing and one that releases only
    // what was received are both visible, and neither can be confused with a
    // send that never retained.
    let source = r"
fn drain(queue) = {
    send(queue, [1, 2, 3])
    send(queue, [4, 5])
    let taken = recv(queue)
    print(toString(listLength(taken)))
}
match Channel(4) {
    Success { value } => drain(value)
    Failure { error: message } => print(message)
}
";

    assert_arc_clean(
        source,
        Some("3\n"),
        "the list still queued must be released by the channel's teardown, \
         not left alive",
    )
}

// [CONCURRENCY-CHANNEL] [FAILURE-EXPLICIT] A capacity the runtime cannot
// honour is an `Error`, never a handle and never an abort: "A zero, negative or
// unallocatable capacity is an `Error`". It once was neither: `channel_create`
// answered `-1`, `recv` returned it AS THE VALUE and codegen read it as a
// pointer (SIGSEGV); then it aborted the process (exit 134, issue #358).
//
// The capacity is reached several ways ON PURPOSE. A check that only inspects
// a literal `Channel(0)` would leave the computed ones poisoning the same
// handle, so a fix at the call site rather than the value cannot pass this.
const REFUSED_CAPACITIES: [(&str, &str); 6] = [
    ("a literal zero", "Channel(0)"),
    ("a literal negative", "Channel(-1)"),
    ("a computed zero", "channelOf(0)"),
    ("a computed negative", "channelOf(-1)"),
    ("a capacity above INT32_MAX", "channelOf(2147483648)"),
    (
        "an unallocatable capacity",
        "channelOf(9223372036854775807)",
    ),
];
const REFUSAL: &str = "refused: Channel capacity must be positive and fit in memory\n";

#[test]
fn an_unusable_capacity_is_an_error_the_program_handles() -> io::Result<()> {
    for (label, call) in REFUSED_CAPACITIES {
        // The Success arm sends before it prints, so a handle that was made
        // anyway, or a send on a refused one, is visible in stdout.
        let source = format!(
            "fn channelOf(n) = Channel(n)\nprint(match {call} {{\n    Success {{ value }} => {{\n        send(value, [1, 2, 3])\n        \"created\"\n    }}\n    Failure {{ error: message }} => \"refused: ${{message}}\"\n}})\nprint(\"still running\")\n"
        );
        let output = run_arc(&source)?;
        let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{label}: a refused capacity must not stop the run. stdout={stdout:?} stderr={stderr}"
        );
        assert_eq!(
            stdout,
            format!("{REFUSAL}still running\n"),
            "{label}: the refusal is the Error arm and the program carries on"
        );
        assert!(
            !stderr.contains("FATAL"),
            "{label}: nothing aborts. stderr={stderr}"
        );
    }
    Ok(())
}

// The other half of the same rule, so a "fix" that refuses every capacity is
// not mistaken for one that refuses the wrong ones. One is the smallest
// POSITIVE capacity and must work end to end, value intact.
#[test]
fn the_smallest_positive_capacity_still_carries_a_value() -> io::Result<()> {
    let source = r"
fn carry(ch) = {
    send(ch, [1, 2, 3])
    let back = recv(ch)
    print(toString(listLength(back)))
}
match Channel(1) {
    Success { value } => carry(value)
    Failure { error: message } => print(message)
}
";

    assert_arc_clean(
        source,
        Some("3\n"),
        "a received value must be released like any other",
    )
}
