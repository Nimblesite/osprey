//! The builtins that hand over what came from outside, an HTTP response or a
//! line of standard input, with each block refused in turn [MEM-REFUSED-STOP]:
//! the whole value, the real reason there is none, or status 71.
use super::refused_builtins::{refuse_each_block, Case, World};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

/// Longer than a page and than one read of the socket.
const LONG: usize = 9001;

/// One request, then `read` on its handle; the handle is freed after.
const REQUESTS: &str = r#"fn given(r) = match r {
    Success { value } => value
    Error { message } => "error ${message}"
}
fn short(text: string) -> string = match length(text) > 1000 {
    true => "${toString(length(text))}: ${take(text, 3)} to ${reverse(take(reverse(text), 3))}"
    false => "${text}"
}
fn asked(path: string) = match httpCreateClient("http://127.0.0.1:${env("OSP_PORT") ?: ""}", 5000) {
    Success { value } => httpGetResponse(value, path, "")
    Error { message } => Error { message: message }
}
fn numbers(r) -> string = match r {
    Success { value } => toString(value)
    Error { message } => "error ${message}"
}
fn summed(r) -> string = match r {
    Success { value } => "${toString(listLength(value))} of ${toString(foldList(value, 0, fn(a: int, b: int) => wrapAdd(a, b)))}"
    Error { message } => "error ${message}"
}
fn body(path: string) -> string = match asked(path) {
    Success { value } => given(httpResponseBody(value))
    Error { message } => "no response: ${message}"
}
fn bytes(path: string) -> string = match asked(path) {
    Success { value } => numbers(httpResponseBodyBytes(value))
    Error { message } => "no response: ${message}"
}
fn counted(path: string) -> string = match asked(path) {
    Success { value } => summed(httpResponseBodyBytes(value))
    Error { message } => "no response: ${message}"
}
fn header(path: string, name: string) -> string = match asked(path) {
    Success { value } => given(httpResponseHeader(value, name))
    Error { message } => "no response: ${message}"
}
fn freed() -> int = match asked("/one") {
    Success { value } => {
        let _done = httpResponseFree(value)
        value
    }
    Error { _ } => -1
}
"#;

const COPY: &[&str] = &["failure reason", "http response body"];
const SHOWN: &[&str] = &["failure reason", "http response body", "join"];
const HEADER: &[&str] = &["failure reason", "httpResponseHeader"];
const REASON: &[&str] = &["failure reason"];

const RESPONSES: &[Case] = &[
    (r#"body("/empty")"#, "", COPY),
    (r#"body("/one")"#, "z", COPY),
    (r#"body("/text")"#, "日 é😀 \"q\"", COPY),
    (r#"short(body("/long"))"#, "9001: vwx to xyz", COPY),
    (r#"body("/missing")"#, "no such page", COPY),
    (r#"bytes("/empty")"#, "[]", COPY),
    (r#"bytes("/one")"#, "[122]", SHOWN),
    (r#"bytes("/bytes")"#, "[0, 1, 127, 128, 255, 0]", SHOWN),
    (r#"counted("/long")"#, "9001 of 985662", COPY),
    (r#"header("/one", "X-Name")"#, "日 value", HEADER),
    (r#"header("/one", "x-nAmE")"#, "日 value", HEADER),
    (r#"header("/one", "X-Empty")"#, "", HEADER),
    (r#"header("/one", "X-Twice")"#, "first", HEADER),
    (
        r#"short(header("/one", "X-Long"))"#,
        "5000: vvv to vvv",
        HEADER,
    ),
    (
        r#"header("/one", "X-Nam")"#,
        "error httpResponseHeader: X-Nam: the response has no such header",
        REASON,
    ),
    (
        r#"header("/one", "")"#,
        "error httpResponseHeader: : the response has no such header",
        REASON,
    ),
    (
        "given(httpResponseBody(freed()))",
        "error httpResponseBody: handle: no response with that handle",
        REASON,
    ),
    (
        "numbers(httpResponseBodyBytes(freed()))",
        "error httpResponseBodyBytes: handle: no response with that handle",
        REASON,
    ),
    (
        r#"given(httpResponseHeader(freed(), "X-Name"))"#,
        "error httpResponseHeader: handle: no response with that handle",
        REASON,
    ),
];

/// The body for a path.
fn page(path: &str) -> Vec<u8> {
    match path {
        "/empty" => Vec::new(),
        "/one" => b"z".to_vec(),
        "/text" => "日 é😀 \"q\"".into(),
        "/bytes" => vec![0, 1, 127, 128, 255, 0],
        // LONG bytes of a to z that end in xyz.
        "/long" => (0..LONG)
            .rev()
            .map(|at| {
                b"zyxwvutsrqponmlkjihgfedcba"
                    .get(at % 26)
                    .copied()
                    .unwrap_or(0)
            })
            .collect(),
        _ => b"no such page".to_vec(),
    }
}

/// One response. A client whose run was stopped has gone, so nothing here fails.
fn answer(mut stream: TcpStream) -> Option<()> {
    let mut asked = Vec::new();
    let mut part = [0; 1024];
    while !asked.windows(4).any(|end| end == b"\r\n\r\n") {
        let read = stream.read(&mut part).ok().filter(|read| *read > 0)?;
        asked.extend_from_slice(part.get(..read)?);
    }
    let asked = String::from_utf8(asked).ok()?;
    let body = page(asked.split(' ').nth(1)?);
    let long = "v".repeat(5000);
    let head = format!(
        "HTTP/1.1 200 OK\r\nX-Name:  日 value \r\nX-Empty:\r\nX-Twice: first\r\nX-Twice: second\r\nX-Long: {long}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(&body).ok()
}

/// [MEM-REFUSED-STOP] "`httpResponseBody` does not call a handle unknown", nor
/// `httpResponseBodyBytes`, nor `httpResponseHeader` a header absent; and
/// [BUILTIN-FILE-ERRMSG] each real failure keeps its own reason.
#[test]
fn each_read_of_a_response_answers_whole_or_stops() -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            drop(std::thread::spawn(|| answer(stream)));
        }
    }));
    let world = World {
        functions: REQUESTS,
        variables: vec![("OSP_PORT", port.to_string())],
        refused: &[": Cannot allocate memory\n"],
        ..World::default()
    };
    refuse_each_block("refused_each_response", RESPONSES, &world);
    Ok(())
}

/// `line(n)` is the line after `n` others, or the end of the input.
const LINES: &str = r#"fn line(n: int) -> string = match input() {
    Some { value } => match n == 0 {
        true => "<${value}>"
        false => line(wrapSub(n, 1))
    }
    None => "the end"
}
"#;

const LINE: &[&str] = &["input"];
const INPUT: &[Case] = &[
    ("line(0)", "<>", LINE),
    ("line(1)", "<a>", LINE),
    ("line(2)", "<  日 é😀\t>", LINE),
    ("toString(length(line(3)))", "9003", LINE),
    ("line(4)", "<>", LINE),
    ("line(5)", "<no newline>", LINE),
    ("line(6)", "the end", LINE),
    ("line(7)", "the end", LINE),
];

/// [MEM-REFUSED-STOP] "`input` does not call it the end of input."
#[test]
fn each_line_of_input_is_whole_or_the_run_stops() {
    let world = World {
        functions: LINES,
        input: format!("\na\n  日 é😀\t\n{}\n\nno newline", "l".repeat(LONG)),
        ..World::default()
    };
    refuse_each_block("refused_each_line", INPUT, &world);
}

/// [MEM-REFUSED-STOP] An input with nothing in it is at its end at once.
#[test]
fn an_empty_input_ends_or_the_run_stops() {
    let world = World {
        functions: LINES,
        ..World::default()
    };
    refuse_each_block("refused_no_input", &[("line(0)", "the end", LINE)], &world);
}
