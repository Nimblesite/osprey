//! HTTP client failures report descriptive reasons (refused, DNS, timeout,
//! TLS handshake, invalid URL) instead of the bare placeholder `"Error"` (#671).
//! Implements [HTTP-STATUS-CLIENT] and [HTTP-RESPONSE-HANDLE].

#![cfg(unix)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn unused_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

struct SilentServer {
    stop: Option<mpsc::Sender<()>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for SilentServer {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.handle.take() {
            drop(handle.join());
        }
    }
}

fn hold_connections(listener: TcpListener, accepts: usize, stop_rx: mpsc::Receiver<()>) {
    let mut held = Vec::new();
    for _ in 0..accepts {
        if let Ok((stream, _)) = listener.accept() {
            held.push(stream);
        }
    }
    let _ = stop_rx.recv();
    drop(held);
}

fn spawn_silent_server(accepts: usize) -> std::io::Result<(u16, SilentServer)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let (stop_tx, stop_rx) = mpsc::channel();
    let handle = thread::spawn(move || hold_connections(listener, accepts, stop_rx));
    Ok((
        port,
        SilentServer {
            stop: Some(stop_tx),
            handle: Some(handle),
        },
    ))
}

fn spawn_plain_tls_rejector(accepts: usize) -> std::io::Result<(u16, thread::JoinHandle<()>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let handle = thread::spawn(move || {
        let mut buf = [0u8; 64];
        for _ in 0..accepts {
            if let Ok((mut stream, _)) = listener.accept() {
                drop(stream.set_read_timeout(Some(Duration::from_millis(500))));
                drop(stream.read(&mut buf));
                drop(stream.write_all(b"HTTP/1.1 200 OK\r\n\r\nplain"));
            }
        }
    });
    Ok((port, handle))
}

fn run_program(program: &Path, memory: &str) -> std::io::Result<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(program)
        .args([
            "--run",
            "--quiet",
            "--no-warnings",
            &format!("--memory={memory}"),
        ])
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{memory} failed:\n{text}");
    Ok(text)
}

fn assert_reason(output: &str, label: &str, needles: &[&str]) {
    let found = output.lines().find(|line| line.starts_with(label));
    assert!(found.is_some(), "missing `{label}` in:\n{output}");
    let line = found.unwrap_or_default();
    assert!(
        !line.ends_with("[Error]"),
        "{label} fell back to bare Error:\n{line}"
    );
    let lower = line.to_ascii_lowercase();
    for needle in needles {
        assert!(
            lower.contains(&needle.to_ascii_lowercase()),
            "{label} missing `{needle}` in:\n{line}"
        );
    }
}

#[test]
fn http_client_errors_name_refused_dns_timeout_tls_and_bad_url(
) -> Result<(), Box<dyn std::error::Error>> {
    let refused_port = unused_port()?;
    let (silent_port, silent_handle) = spawn_silent_server(2)?;
    let (tls_port, tls_handle) = spawn_plain_tls_rejector(2)?;

    let source = format!(
        r#"fn probe(label, base, path, timeout) = match httpCreateClient(base, timeout) {{
    Error {{ message }} => print("${{label}}=[${{message}}]")
    Success {{ value }} => {{
        let result = httpGetResponse(value, path, "")
        let _closed = httpCloseClient(value)
        match result {{
            Success {{ value: resp }} => {{
                let _freed = httpResponseFree(resp)
                print("${{label}}=OK")
            }}
            Error {{ message }} => print("${{label}}=[${{message}}]")
        }}
    }}
}}

probe("badurl", "http://:0/", "/", 500)
probe("refused", "http://127.0.0.1:{refused_port}", "/refused", 1000)
probe("dns", "https://no-such-host.invalid", "/dns", 1000)
probe("timeout", "http://127.0.0.1:{silent_port}", "/slow", 150)
probe("tls", "https://127.0.0.1:{tls_port}", "/tls", 1000)
"#
    );

    let root = std::env::temp_dir().join(format!("osprey_http_err_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&root));
    std::fs::create_dir_all(&root)?;
    let program = root.join("probe.osp");
    std::fs::write(&program, source)?;

    for memory in ["gc", "arc"] {
        let out = run_program(&program, memory)?;
        assert_reason(&out, "badurl=", &["http client:", "invalid url"]);
        assert_reason(&out, "refused=", &["http connect:", "127.0.0.1", "refused"]);
        assert_reason(
            &out,
            "dns=",
            &["http connect:", "no-such-host.invalid", "dns"],
        );
        assert_reason(
            &out,
            "timeout=",
            &["http response:", "timed out after 150 ms"],
        );
        assert_reason(&out, "tls=", &["http tls:", "127.0.0.1"]);
    }

    drop(silent_handle);
    drop(tls_handle.join());
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
