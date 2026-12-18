//! [HTTP-SERVER-KEEPALIVE] #679: a server held open by `httpKeepAlive` keeps
//! serving after `main` returns, and its handlers still read every file-scope
//! value as `main` left it. Before the fix `main` released them first, so each
//! reply after `main` returned read ` [] false`. The client is this test, not a
//! fiber, so the program's own `/stop` route ends it and ARC must exit clean.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_SERVER: &str = r#"
let KINDS = ["md", "markdown"]
let NAME = "cms"
let SERVER = httpCreateServer(testPort(OFFSET), "127.0.0.1") ?: -1

fn reply(body) = HttpResponse {
    status: 200,
    headers: "",
    contentType: "text/plain",
    streamFd: (0 - 1),
    isComplete: true,
    partialBody: body
}

fn route(_method: string, path: string, _headers: string, _body: string) = match path {
    "/stop" => reply("stopping ${toString(httpStopServer(SERVER) ?: -1)}")
    _ => reply("${NAME} ${toString(KINDS)} ${toString(listContains(KINDS, "md"))}")
}

fn main() = {
    let _listening = httpListen(SERVER, route) ?: -1
    let held = httpKeepAlive(SERVER) ?: -1
    print("main returns: kept=${held} ${NAME} ${toString(KINDS)}")
}
"#;

const ML_SERVER: &str = r#"
KINDS = ["md", "markdown"]
NAME = "cms"
SERVER = httpCreateServer (testPort OFFSET) "127.0.0.1" ?: -1

reply : string -> HttpResponse
reply body = HttpResponse(
    status = 200,
    headers = "",
    contentType = "text/plain",
    streamFd = (0 - 1),
    isComplete = true,
    partialBody = body
)

route : (string, string, string, string) -> HttpResponse
route (_method, path, _headers, _body) = match path
    "/stop" => reply "stopping ${toString (httpStopServer SERVER ?: -1)}"
    _ => reply "${NAME} ${toString KINDS} ${toString (listContains KINDS "md")}"

main () =
    _listening = httpListen SERVER route ?: -1
    held = httpKeepAlive SERVER ?: -1
    print "main returns: kept=${held} ${NAME} ${toString KINDS}"
"#;

const MAIN_LINE: &str = r#"main returns: kept=0 cms ["md", "markdown"]"#;
const KEPT_BODY: &str = r#"cms ["md", "markdown"] true"#;
const PATHS: [&str; 4] = ["/", "/content/index.md", "/media/logo.svg", "/again"];
const EXIT_WAIT: Duration = Duration::from_secs(10);

/// Compiles `source` under `memory` to a native binary in `dir`.
fn compile(
    dir: &Path,
    name: &str,
    source: &str,
    memory: &str,
) -> std::io::Result<std::path::PathBuf> {
    let path = dir.join(name);
    let exe = dir.join(format!("{name}.{memory}"));
    std::fs::write(&path, source)?;
    let out = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&path)
        .args(["--compile", "--quiet", &format!("--memory={memory}"), "-o"])
        .arg(&exe)
        .output()?;
    assert!(
        out.status.success(),
        "{name} {memory}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(exe)
}

/// One `GET path` over a fresh connection; the reply's status line and body.
fn get(port: u16, path: &str) -> std::io::Result<(String, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(EXIT_WAIT))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
    )?;
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply)?;
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or((&reply, ""));
    Ok((
        head.lines().next().unwrap_or("").to_owned(),
        body.to_owned(),
    ))
}

/// Waits for the server's own exit after `/stop`, killing it past `EXIT_WAIT`.
fn exited(child: &mut Child) -> std::io::Result<bool> {
    let started = Instant::now();
    while started.elapsed() < EXIT_WAIT {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.kill()?;
    Ok(false)
}

/// Runs one build: `main` returns, then every request still reads the values.
fn serve(exe: &Path, memory: &str, offset: u16) -> std::io::Result<()> {
    let mut child = Command::new(exe)
        .env(
            "OSP_TEST_PORT_BASE",
            super::testkit::test_port_base()?.to_string(),
        )
        .env("OSPREY_ARC_DEBUG", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdout = BufReader::new(
        child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?,
    );
    let mut line = String::new();
    let _ = stdout.read_line(&mut line)?;
    assert_eq!(line.trim_end(), MAIN_LINE, "{memory}");
    let port = super::testkit::test_port(offset)?;
    for path in PATHS {
        assert_eq!(
            get(port, path)?,
            ("HTTP/1.1 200 OK".to_owned(), KEPT_BODY.to_owned()),
            "{memory} {path}"
        );
    }
    assert_eq!(get(port, "/stop")?.1, "stopping 0", "{memory}");
    assert!(
        exited(&mut child)?,
        "{memory}: the server did not exit after /stop"
    );
    let mut stderr = String::new();
    let _ = child
        .stderr
        .take()
        .ok_or_else(|| std::io::Error::other("no stderr"))?
        .read_to_string(&mut stderr)?;
    assert!(
        memory != "arc" || stderr.contains(super::ARC_CLEAN),
        "{memory}: {stderr}"
    );
    Ok(())
}

#[test]
fn a_kept_alive_server_reads_file_scope_values_after_main_in_default_and_ml() -> std::io::Result<()>
{
    let dir = super::testkit::scratch_dir("http_keep_alive_globals")?;
    let mut offset = 10;
    for (name, source) in [("kept.osp", DEFAULT_SERVER), ("kept.ospml", ML_SERVER)] {
        for memory in ["gc", "arc"] {
            let exe = compile(
                &dir,
                name,
                &source.replace("OFFSET", &offset.to_string()),
                memory,
            )?;
            serve(&exe, memory, offset)?;
            offset += 1;
        }
    }
    drop(std::fs::remove_dir_all(&dir));
    Ok(())
}
