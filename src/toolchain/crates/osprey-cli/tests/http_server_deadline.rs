//! End-to-end tests for [ERR-FIBER-SERVER-DEADLINE]:
//! timed `httpListen` runs each request under a per-request deadline budget,
//! runs `finally` cleanup exact-once on expiry, answers 503 with `Connection: close`
//! without leaking ARC objects, leaves app-generated 503 responses intact, and
//! accepts untimed total handlers in Default and ML. `keep_alive` covers a
//! server that outlives `main` [HTTP-SERVER-KEEPALIVE].

#![cfg(unix)]

#[path = "http_server_deadline/keep_alive.rs"]
mod keep_alive;
#[path = "common/repo_root.rs"]
mod repo_root;
#[path = "../../testkit.rs"]
mod testkit;

use std::process::Command;

const ARC_CLEAN: &str = "[osp-arc] exit: 0 live objects";

const DEFAULT_TIMED_SERVER: &str = r#"
extern fn usleep(usec: int) -> int

fn spin(n: int) -> int = spin(wrapAdd(n, 1))

fn reply(status: int, body: string) -> HttpResponse = HttpResponse {
    status: status,
    headers: "Content-Type: text/plain\r\n",
    contentType: "text/plain",
    streamFd: -1,
    isComplete: true,
    partialBody: body
}

effect Stop { control abort stop: fn(string) -> never }

fn ready() -> HttpResponse = {
    handle Stop {
        stop why => reply(500, why)
        finally => {
            sleep(150)
            print("cleanup:ready")
        }
    }
    reply(200, "in-time")
}

fn route(method: string, path: string, _headers: string, _body: string) -> HttpResponse = {
    match path {
        "/ready" => ready()
        "/ok" => reply(200, "fast:${method}")
        "/app503" => reply(503, "custom-busy")
        "/spin" => {
            let spun = try { spin(0) } finally { print("cleanup:spin") }
            let _ = spun ?: 0
            reply(200, "unreachable")
        }
        "/sleep" => {
            match try { sleep(5000) } finally { print("cleanup:sleep") } {
                Success { value } => value
                Error { message } => print("sleep failed: ${message}")
            }
            reply(200, "late")
        }
        "/extern" => {
            let slept = try { usleep(150000) } finally { print("cleanup:extern") }
            let _ = slept ?: 0
            reply(200, "after-usleep")
        }
        _ => reply(404, "missing")
    }
}

fn fetch(port: int, path: string) -> string = {
    match httpCreateClient("http://127.0.0.1:${port}", 5000) {
        Success { value: client } => {
            let out = match httpGetResponse(client, path, "") {
                Success { value: resp } => {
                    let st = httpResponseStatus(resp) ?: -1
                    let body = httpResponseBody(resp) ?: "err"
                    let _ = httpResponseFree(resp) ?: 0
                    "${st}:${body}"
                }
                Error { message: error } => "req-err:${error}"
            }
            let _ = httpCloseClient(client) ?: 0
            out
        }
        Error { message: error } => "client-err:${error}"
    }
}

fn main() = {
    let port = testPort(0)
    match httpCreateServer(port, "127.0.0.1") {
        Success { value: server } => {
            match httpListen(server, route, deadline: 50) {
                Success => {
                    let r1 = fetch(port, "/ok")
                    print("ok=${r1}")
                    let dup = match httpListen(server, route, deadline: 5000) {
                        Success => "unexpected-ok"
                        Error { message: _ } => "refused"
                    }
                    print("dup=${dup}")
                    let r2 = fetch(port, "/app503")
                    print("app503=${r2}")
                    let r3 = fetch(port, "/spin")
                    print("spin=${r3}")
                    let t0 = monotonicMillis()
                    let r4 = fetch(port, "/sleep")
                    let sleepMs = wrapSub(monotonicMillis(), t0)
                    print("sleep=${r4}")
                    print("sleep_ms=${sleepMs}")
                    let r5 = fetch(port, "/extern")
                    print("extern=${r5}")
                    let r7 = fetch(port, "/ready")
                    print("ready=${r7}")
                    let r6 = fetch(port, "/ok")
                    print("after=${r6}")
                }
                Error { message: error } => print("listen-err:${error}")
            }
            let _ = httpStopServer(server) ?: 0
        }
        Error { message: error } => print("create-err:${error}")
    }
}
"#;

const ML_TIMED_AND_TOTAL: &str = r#"
spin : int -> int
spin n = spin (wrapAdd (n, 1))

reply (st, body) = HttpResponse(
    status = st,
    headers = "Content-Type: text/plain\r\n",
    contentType = "text/plain",
    streamFd = (0 - 1),
    isComplete = true,
    partialBody = body
)

timedRoute (_m, path, _h, _b) = match path
    "/ok" => reply (200, "ml-ok")
    "/spin" =>
        spun =
            try
                spin 0
            finally
                print "ml-cleanup:spin"
        _ = spun ?: 0
        reply (200, "unreachable")
    _ => reply (404, "missing")

totalRoute (_m, _p, _h, _b) = reply (200, "total-ok")

fetch (port, path) = match httpCreateClient ("http://127.0.0.1:${port}", 5000)
    Success client =>
        out = match httpGetResponse (client, path, "")
            Success resp =>
                st = httpResponseStatus resp ?: -1
                body = httpResponseBody resp ?: "err"
                _ = httpResponseFree resp ?: 0
                "${st}:${body}"
            Error error => "req-err:${error}"
        _ = httpCloseClient client ?: 0
        out
    Error error => "client-err:${error}"

main () =
    p1 = testPort 2
    match httpCreateServer (p1, "127.0.0.1")
        Success s1 =>
            match httpListen s1 timedRoute (deadline: 50)
                Success _ =>
                    r1 = fetch (p1, "/ok")
                    print "ml-ok=${r1}"
                    r2 = fetch (p1, "/spin")
                    print "ml-spin=${r2}"
                Error error => print "ml-listen-err:${error}"
            _ = httpStopServer s1 ?: 0
        Error error => print "ml-create-err:${error}"
    p2 = testPort 3
    match httpCreateServer (p2, "127.0.0.1")
        Success s2 =>
            match httpListen s2 totalRoute
                Success _ =>
                    r3 = fetch (p2, "/any")
                    print "total=${r3}"
                Error error => print "total-listen-err:${error}"
            _ = httpStopServer s2 ?: 0
        Error error => print "total-create-err:${error}"
"#;

fn run_program(name: &str, source: &str, memory: &str) -> std::io::Result<(String, String)> {
    let dir = testkit::scratch_dir(&format!("http_server_deadline_{name}_{memory}"))?;
    let path = dir.join(name);
    std::fs::write(&path, source)?;
    let bin = env!("CARGO_BIN_EXE_osprey");
    let port_base = testkit::test_port_base()?;
    let mut cmd = Command::new(bin);
    let _ = cmd
        .current_dir(repo_root::repo_root())
        .arg(&path)
        .args(["--run", "--quiet", &format!("--memory={memory}")])
        .env("OSP_TEST_PORT_BASE", port_base.to_string());
    if memory == "arc" {
        let _ = cmd.env("OSPREY_ARC_DEBUG", "1");
    }
    let out = cmd.output()?;
    drop(std::fs::remove_dir_all(&dir));
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "{name} {memory} exited {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    Ok((stdout, stderr))
}

/// `/ready` has its answer before the deadline, and its `finally` ends after it.
/// The server still serves the next request.
fn assert_ready_in_time(lines: &[&str], memory: &str) {
    assert!(lines.contains(&"ready=200:in-time"), "{memory}: {lines:?}");
    assert!(lines.contains(&"cleanup:ready"), "{memory}: {lines:?}");
    assert!(lines.contains(&"after=200:fast:GET"), "{memory}: {lines:?}");
}

#[test]
fn timed_http_server_enforces_deadline_cleanup_and_arc_safety_in_default() -> std::io::Result<()> {
    for memory in ["gc", "arc"] {
        let (stdout, stderr) = run_program("timed_default.osp", DEFAULT_TIMED_SERVER, memory)?;
        let lines: Vec<_> = stdout.lines().collect();
        assert!(lines.contains(&"ok=200:fast:GET"), "{memory}: {stdout}");
        assert!(lines.contains(&"dup=refused"), "{memory}: {stdout}");
        assert!(
            lines.contains(&"app503=503:custom-busy"),
            "{memory}: {stdout}"
        );
        assert!(
            lines.contains(&"spin=503:Service Unavailable"),
            "{memory}: {stdout}"
        );
        assert!(
            lines.contains(&"sleep=503:Service Unavailable"),
            "{memory}: {stdout}"
        );
        assert!(
            lines.contains(&"extern=503:Service Unavailable"),
            "{memory}: {stdout}"
        );
        assert_ready_in_time(&lines, memory);
        assert_eq!(
            lines.iter().filter(|&&l| l == "cleanup:spin").count(),
            1,
            "{stdout}"
        );
        assert_eq!(
            lines.iter().filter(|&&l| l == "cleanup:sleep").count(),
            1,
            "{stdout}"
        );
        assert_eq!(
            lines.iter().filter(|&&l| l == "cleanup:extern").count(),
            1,
            "{stdout}"
        );
        // Bounded wake: /sleep (sleep(5000)) must wake at the 50ms deadline,
        // measured around that request alone so an uninterruptible 5s sleep fails.
        let sleep_ms: i64 = lines
            .iter()
            .find_map(|l| l.strip_prefix("sleep_ms="))
            .and_then(|v| v.parse().ok())
            .unwrap_or(i64::MAX);
        assert!(
            (0..2000).contains(&sleep_ms),
            "{memory} /sleep took {sleep_ms}ms (expected < 2000ms)\n{stdout}"
        );
        if memory == "arc" {
            assert_eq!(stderr.matches(ARC_CLEAN).count(), 1, "{stderr}");
        }
    }
    Ok(())
}

#[test]
fn timed_and_total_http_server_work_in_ml_on_gc_and_arc() -> std::io::Result<()> {
    for memory in ["gc", "arc"] {
        let (stdout, stderr) = run_program("timed_ml.ospml", ML_TIMED_AND_TOTAL, memory)?;
        let lines: Vec<_> = stdout.lines().collect();
        assert!(lines.contains(&"ml-ok=200:ml-ok"), "{memory}: {stdout}");
        assert!(
            lines.contains(&"ml-spin=503:Service Unavailable"),
            "{memory}: {stdout}"
        );
        assert!(lines.contains(&"total=200:total-ok"), "{memory}: {stdout}");
        assert_eq!(
            lines.iter().filter(|&&l| l == "ml-cleanup:spin").count(),
            1,
            "{stdout}"
        );
        if memory == "arc" {
            assert_eq!(stderr.matches(ARC_CLEAN).count(), 1, "{stderr}");
        }
    }
    Ok(())
}
