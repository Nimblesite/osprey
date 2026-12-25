//! A test program's runaway costs the whole machine, so each run sits in its own
//! process group and the group dies at its memory or time budget. Every run
//! records its peak group RSS and elapsed time, so a killed or over-cap run says
//! what it was doing (the memory safety plan).
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The memory and time a run may use before its process group is killed.
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    pub(crate) memory_mb: u64,
    pub(crate) deadline: Duration,
}

const POLL: Duration = Duration::from_millis(10);
const RSS_SAMPLE_INTERVAL: Duration = Duration::from_millis(200);

fn scaled_deadline(deadline: Duration) -> Duration {
    let scale = std::env::var("OSPREY_TEST_DEADLINE_SCALE")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 1.0)
        .unwrap_or(1.0);
    deadline.mul_f64(scale)
}

pub(crate) struct Bounded {
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) code: Option<i32>,
    /// Why the group was killed, when it was.
    pub(crate) stopped: Option<String>,
    pub(crate) peak_mb: u64,
    pub(crate) elapsed: Duration,
}

impl Bounded {
    /// One line naming the run's exit, peak memory and time.
    pub(crate) fn summary(&self) -> String {
        let exit = self
            .code
            .map_or_else(|| "killed by a signal".to_string(), |c| format!("exit {c}"));
        let stop = self
            .stopped
            .as_deref()
            .map_or_else(String::new, |why| format!(", {why}"));
        format!(
            "{exit}, peak {} MiB, {:.1?}{stop}",
            self.peak_mb, self.elapsed
        )
    }
}

/// Resident memory of every process in `group`, in MiB.
fn group_rss_mb(group: u32) -> io::Result<u64> {
    let listing = Command::new("ps").args(["-axo", "pgid=,rss="]).output()?;
    let text = String::from_utf8_lossy(&listing.stdout).into_owned();
    let kib: u64 = text
        .lines()
        .filter_map(|line| line.trim().split_once(char::is_whitespace))
        .filter(|row| row.0.parse() == Ok(group))
        .filter_map(|row| row.1.trim().parse::<u64>().ok())
        .sum();
    Ok(kib / 1024)
}

/// Ends every process in the group `leader` started; a group already gone is
/// no error. The `--` matters: without it, procps 4.0.4 (Ubuntu 24.04) reads
/// `-1234` as an option and signals `-1`, every process the user owns.
pub(crate) fn kill_group(leader: u32) -> io::Result<()> {
    let group = format!("-{leader}");
    Command::new("kill")
        .args(["-KILL", "--", &group])
        .output()
        .map(drop)
}

/// Runs `command` in its own process group under `budget`. Both streams go to
/// files, so a chatty program can't fill a pipe nobody drains while it is watched.
pub(crate) fn run_command(mut command: Command, stem: &str, budget: Budget) -> io::Result<Bounded> {
    let out_path = std::env::temp_dir().join(format!("{stem}.stdout"));
    let err_path = std::env::temp_dir().join(format!("{stem}.stderr"));
    let mut child = command
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out_path)?)
        .stderr(std::fs::File::create(&err_path)?)
        .process_group(0)
        .spawn()?;
    let started = Instant::now();
    let deadline = scaled_deadline(budget.deadline);
    let mut last_rss_sample: Option<Instant> = None;
    let mut peak_mb = 0;
    let mut last_rss = 0;
    let (status, stopped) = loop {
        if let Some(status) = child.try_wait()? {
            break (status, None);
        }
        let sample_due = last_rss_sample.is_none_or(|prev| prev.elapsed() >= RSS_SAMPLE_INTERVAL);
        if sample_due {
            last_rss = group_rss_mb(child.id())?;
            peak_mb = peak_mb.max(last_rss);
            last_rss_sample = Some(Instant::now());
        }
        if last_rss > budget.memory_mb || started.elapsed() > deadline {
            kill_group(child.id())?;
            let why = format!(
                "stopped at {last_rss} MiB after {:.1?} (budget {} MiB, {:?})",
                started.elapsed(),
                budget.memory_mb,
                deadline
            );
            break (child.wait()?, Some(why));
        }
        std::thread::sleep(POLL);
    };
    let stdout = std::fs::read_to_string(&out_path)?;
    let stderr = std::fs::read_to_string(&err_path)?;
    std::fs::remove_file(&out_path)?;
    std::fs::remove_file(&err_path)?;
    Ok(Bounded {
        stdout,
        stderr,
        code: status.code(),
        stopped,
        peak_mb,
        elapsed: started.elapsed(),
    })
}
