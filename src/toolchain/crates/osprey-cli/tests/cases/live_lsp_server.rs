//! Isolated `osprey lsp` process and per-test `TMPDIR` harness shared by
//! `live_profiler_lsp.rs`.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::live_fixture::{listed_samples, listed_session, Fixture, POLL, RECORDING_DEADLINE};
use super::testkit;

/// Per-test isolated `TMPDIR` and document root, removed on drop.
pub(super) struct Scratch(PathBuf);

impl Scratch {
    pub(super) fn new(tag: &str) -> Self {
        Self(testkit::scratch_dir(&format!("live_lsp_{tag}")).expect("isolated scratch dir"))
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }

    pub(super) fn uri(&self, file: &str) -> String {
        format!("file://{}", self.0.join(file).display())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// `osprey lsp` with its stdio, killed on drop.
pub(super) struct Server {
    pub(super) child: Child,
    pub(super) stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Server {
    /// The server sees the fixture's `TMPDIR`, so it finds its endpoint where
    /// every program's endpoint lives: `$TMPDIR/osprey-diagnostics-<uid>`.
    pub(super) fn start(fixture: &Fixture) -> Self {
        Self::start_in(&fixture.tmp)
    }

    pub(super) fn start_in(directory: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_osprey"))
            .arg("lsp")
            .env("TMPDIR", directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("osprey lsp starts");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Self {
            child,
            stdin,
            stdout,
        }
    }

    pub(super) fn send(&mut self, message: &Value) {
        let body = message.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
        self.stdin.flush().expect("flush");
    }

    pub(super) fn read(&mut self) -> Value {
        let mut length = 0;
        loop {
            let mut header = String::new();
            assert!(
                self.stdout.read_line(&mut header).expect("header") > 0,
                "the server closed its stdout"
            );
            match header.trim_end().strip_prefix("Content-Length: ") {
                Some(n) => length = n.parse().expect("length"),
                None if header.trim_end().is_empty() => break,
                None => {}
            }
        }
        let mut body = vec![0; length];
        self.stdout.read_exact(&mut body).expect("body");
        serde_json::from_slice(&body).expect("json")
    }

    /// Send a request and return its response, skipping notifications.
    pub(super) fn request(&mut self, id: i64, method: &str, params: &Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let message = self.read();
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    pub(super) fn command(&mut self, id: i64, name: &str, params: &Value) -> Value {
        let command =
            json!({ "command": format!("osprey.lspProfiler.{name}"), "arguments": [params] });
        let reply = self.request(id, "workspace/executeCommand", &command);
        reply
            .get("result")
            .cloned()
            .unwrap_or_else(|| panic!("{name} failed: {reply}"))
    }

    /// Poll `cpu.list` until `session` has recorded `enough` samples.
    pub(super) fn await_samples(&mut self, session: &Value, enough: i64) {
        let deadline = Instant::now() + RECORDING_DEADLINE;
        for id in 1_000.. {
            let list = self.command(id, "cpu.list", &json!({}));
            if listed_samples(listed_session(&list, session)) >= enough {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{enough} samples not recorded in {RECORDING_DEADLINE:?}: {list}"
            );
            std::thread::sleep(POLL);
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn terminate_server(pid: u32) {
    assert!(Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .expect("terminate unresponsive test server")
        .success());
}

pub(super) fn with_server_deadline(
    mut server: Server,
    deadline: Duration,
    run: impl FnOnce(&mut Server) -> Value + Send + 'static,
) -> Result<Value, std::sync::mpsc::RecvTimeoutError> {
    let pid = server.child.id();
    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let reply = run(&mut server);
        drop(sender.send(reply));
    });
    let reply = receiver.recv_timeout(deadline);
    if matches!(reply, Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
        terminate_server(pid);
    }
    drop(worker.join());
    reply
}

/// `shutdown` then `exit`, and the server leaves by itself, cleanly and on
/// time. Killing it instead can land while it writes its coverage profile, and
/// one truncated profile fails the whole CI coverage merge.
pub(super) fn timely_shutdown(
    server: Server,
    id: i64,
) -> Result<Value, std::sync::mpsc::RecvTimeoutError> {
    with_server_deadline(server, Duration::from_secs(3), move |server| {
        let reply = server.request(id, "shutdown", &Value::Null);
        server.send(&json!({ "jsonrpc": "2.0", "method": "exit" }));
        assert!(server.child.wait().expect("server exits").success());
        reply
    })
}
