use super::*;
use crate::test_support::ADD_SRC as SRC;
use crate::wire::assert_at;
use lspkit_server::jsonrpc::read_message;
use serde_json::json;
use tokio::io::{duplex, DuplexStream};

const URI: &str = "file:///a.osp";
const ML_URI: &str = "file:///a.ospml";

/// An in-process LSP client driving [`serve`] over two duplex pipes: one for
/// requests (client -> server) and one for responses (server -> client).
struct Harness {
    to_server: DuplexStream,
    from_server: BufReader<DuplexStream>,
    engine: OspreyEngine,
    join: tokio::task::JoinHandle<Result<(), ServerError>>,
    /// Whether the server's diagnostics progress has begun and not ended.
    checking: bool,
}

impl Harness {
    fn start() -> Self {
        let (client_writes, server_reads) = duplex(1 << 16);
        let (server_writes, client_reads) = duplex(1 << 16);
        let engine = OspreyEngine::new(Vfs::new(ENCODING));
        let writer: SharedWriter = Arc::new(MessageWriter::new(Box::new(server_writes)));
        let bus = lspkit_server::DiagnosticsBus::new();
        let attached = bus.attach(Arc::new(LspSink {
            writer: Arc::clone(&writer),
        }));
        assert_eq!(attached, 1, "exactly one diagnostics sink attached");
        let dispatcher = build_dispatcher(&engine);
        let engine_for_loop = engine.clone();
        let join = tokio::spawn(async move {
            let reader: BoxedReader = Box::new(server_reads);
            let mut reader = BufReader::new(reader);
            let host = ProfilerHost::new(&writer);
            let queue = work::Queue::start(&engine_for_loop, &bus, &dispatcher, &writer);
            serve(&mut reader, &queue, &host).await
        });
        Self {
            to_server: client_writes,
            from_server: BufReader::new(client_reads),
            engine,
            join,
            checking: false,
        }
    }

    async fn send(&mut self, message: &Message) {
        let body = serde_json::to_vec(message).expect("serialize");
        self.send_raw(&body).await;
    }

    /// Frame and send arbitrary JSON bytes (for malformed/edge-case messages).
    async fn send_raw(&mut self, body: &[u8]) {
        use tokio::io::AsyncWriteExt as _;
        let header = format!("Content-Length: {}\r\n\r\n", body.len());
        self.to_server
            .write_all(header.as_bytes())
            .await
            .expect("write header");
        self.to_server.write_all(body).await.expect("write body");
        self.to_server.flush().await.expect("flush");
    }

    async fn request(&mut self, id: i64, method: &str, params: Value) -> Message {
        self.send(&Message::request(RequestId::Number(id), method, params))
            .await;
        self.read_response_for(id).await
    }

    async fn notify(&mut self, method: &str, params: Value) {
        self.send(&Message::notification(method, params)).await;
    }

    /// Open a `version: 1` document at [`URI`] with `text` and return the
    /// first published message (the diagnostics for the freshly-opened doc).
    async fn open(&mut self, text: &str) -> Message {
        self.open_at(URI, text).await
    }

    async fn open_at(&mut self, uri: &str, text: &str) -> Message {
        self.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "version": 1, "text": text } }),
        )
        .await;
        self.next_report().await
    }

    /// A harness whose client shows work-done progress, so [`settled`] can
    /// wait until every queued diagnostic is published.
    async fn start_with_progress() -> Self {
        let mut h = Self::start();
        drop(h.request(1, "initialize", with_progress(json!({}))).await);
        h
    }

    /// The next `publishDiagnostics`, past any progress the server reports.
    async fn next_report(&mut self) -> Message {
        loop {
            let message = self.read_message().await;
            if message.method.as_deref() == Some("textDocument/publishDiagnostics") {
                return message;
            }
        }
    }

    /// Send `method` with `params` and assert the reply is a null result
    /// (neither `result` nor `error`) — the empty-result short-circuit path.
    async fn assert_null_request(&mut self, id: i64, method: &str, params: Value) {
        let reply = self.request(id, method, params).await;
        assert!(is_null_result(&reply), "{method}: {reply:?}");
    }

    /// Prove the read/route loop is still serving after a benign edge-case
    /// input: an `initialize` must come back with a result. `why` annotates
    /// the survival the test is asserting.
    async fn assert_still_serving(&mut self, id: i64, why: &str) {
        let init = self.request(id, "initialize", json!({})).await;
        assert!(init.result.is_some(), "{why}");
    }

    /// Read messages until the response carrying `id` arrives, returning it.
    /// Notifications (e.g. `publishDiagnostics`) encountered first are dropped.
    async fn read_response_for(&mut self, id: i64) -> Message {
        loop {
            let message = self.read_message().await;
            if message.id == Some(RequestId::Number(id)) {
                return message;
            }
        }
    }

    async fn read_message(&mut self) -> Message {
        let message = read_message(&mut self.from_server).await.expect("read");
        self.checking = (self.checking || sweep_progress(&message, "begin"))
            && !sweep_progress(&message, "end");
        message
    }

    async fn shutdown_and_exit(mut self) {
        self.notify("exit", Value::Null).await;
        let outcome = self.join.await.expect("join");
        assert!(outcome.is_ok(), "serve exited cleanly: {outcome:?}");
    }
}

mod library_uses;
mod manifest_errors;
mod manifest_quiet;
mod project_features;
mod project_tests;

async fn assert_refreshed(h: &mut Harness, uri: &str, expected: &Value) {
    let notification = tokio::time::timeout(std::time::Duration::from_secs(3), h.next_report())
        .await
        .expect("dependent diagnostics must be republished");
    let params = notification.params.expect("diagnostics notification");
    assert_eq!(
        notification.method.as_deref(),
        Some("textDocument/publishDiagnostics")
    );
    assert_at(&params, "/uri", uri);
    assert_eq!(params.get("diagnostics"), Some(expected));
}

fn text_doc(uri: &str) -> Value {
    json!({ "textDocument": { "uri": uri } })
}

fn position_params(uri: &str, line: u32, character: u32) -> Value {
    json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character }
    })
}

/// A JSON-RPC `result: null` round-trips as an absent `result` field (serde
/// maps JSON `null` to `Option::None`), so a "null result" reply is one that
/// carries neither a `result` nor an `error`.
fn is_null_result(message: &Message) -> bool {
    message.result.is_none() && message.error.is_none()
}

/// The array carried by a request's `result`, cloned out for inspection.
fn completion_items(message: &Message) -> Vec<Value> {
    let list = message
        .result
        .as_ref()
        .unwrap_or_else(|| panic!("completion result"));
    assert_eq!(list.pointer("/isIncomplete"), Some(&Value::Bool(true)));
    list.pointer("/items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| panic!("completion items"))
}

fn array_result(message: &Message, what: &str) -> Vec<Value> {
    message
        .result
        .as_ref()
        .unwrap_or_else(|| panic!("{what} result"))
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("{what} array"))
}

/// The string at `pointer` within `value`, owned for downstream `contains`
/// checks.
fn str_at(value: &Value, pointer: &str) -> String {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("string at {pointer}"))
        .to_owned()
}

/// The string at `pointer` collected across every element of `items` (e.g.
/// every symbol `/name` or completion `/label`).
fn field_values<'a>(items: &'a [Value], pointer: &str) -> Vec<&'a str> {
    items
        .iter()
        .filter_map(|item| item.pointer(pointer).and_then(Value::as_str))
        .collect()
}

/// The first element of `items` whose `pointer` field equals `expected`.
fn find_by<'a>(items: &'a [Value], pointer: &str, expected: &str) -> &'a Value {
    items
        .iter()
        .find(|item| item.pointer(pointer) == Some(&Value::from(expected)))
        .unwrap_or_else(|| panic!("{expected} at {pointer}"))
}

mod bursts;
mod features;
mod idle_proof;
mod profiler;
mod sync;
mod transport;
mod watched;

#[tokio::test]
async fn signature_quick_fix_is_versioned_and_removes_only_the_header() {
    let mut h = Harness::start();
    let source =
        "decorate : string -> string\ndecorate text = text + \"!\"\nprint (decorate \"a\")\n";
    let published = h.open_at(ML_URI, source).await;
    let params = published.params.expect("diagnostic notification");
    let diagnostics = params
        .get("diagnostics")
        .and_then(Value::as_array)
        .expect("diagnostics");
    assert_eq!(diagnostics.len(), 1, "one whole signature: {params}");
    assert_eq!(
        diagnostics.first().expect("one warning")["code"],
        "redundant-annotation"
    );
    let response = h
        .request(
            80,
            "textDocument/codeAction",
            json!({
                "textDocument": { "uri": ML_URI },
                "range": {"start":{"line":0,"character":4},"end":{"line":0,"character":4}},
                "context": {"diagnostics":diagnostics,"only":["quickfix"]}
            }),
        )
        .await;
    assert!(response.error.is_none(), "quickfix route: {response:?}");
    let actions = array_result(&response, "signature quickfix");
    assert_eq!(actions.len(), 1, "one deletion action: {actions:?}");
    let action = actions.first().expect("one action");
    assert_at(action, "/title", "Remove redundant type signature");
    assert_at(action, "/kind", "quickfix");
    assert_at(action, "/isPreferred", true);
    assert_at(action, "/edit/documentChanges/0/textDocument/version", 1);
    assert_at(action, "/edit/documentChanges/0/textDocument/uri", ML_URI);
    assert_at(action, "/edit/documentChanges/0/edits/0/newText", "");
    assert_at(
        action,
        "/edit/documentChanges/0/edits/0/range/start/line",
        0,
    );
    assert_at(action, "/edit/documentChanges/0/edits/0/range/end/line", 1);
    assert_eq!(action.get("diagnostics"), params.get("diagnostics"));
    h.shutdown_and_exit().await;
}

/// The diagnostics a `publishDiagnostics` notification carries.
fn diagnostics(published: &Message) -> Option<&Value> {
    published
        .params
        .as_ref()
        .and_then(|params| params.get("diagnostics"))
}

/// `initialize` params for a client that shows work-done progress, as VS Code
/// does: the workspace sweep then reports when it begins and ends.
fn with_progress(mut params: Value) -> Value {
    let capabilities = json!({"window": {"workDoneProgress": true}});
    if let Some(fields) = params.as_object_mut() {
        drop(fields.insert("capabilities".into(), capabilities));
    }
    params
}

/// Whether `message` is the workspace sweep's progress of `kind`.
fn sweep_progress(message: &Message, kind: &str) -> bool {
    message.method.as_deref() == Some("$/progress")
        && message
            .params
            .as_ref()
            .and_then(|params| params.pointer("/value/kind"))
            == Some(&json!(kind))
}

/// Every diagnostic the server publishes up to the barrier request's reply and,
/// when diagnostics work began meanwhile, until it ends: requests are answered
/// while files are still being checked [LSP-DIAGNOSTICS-SCOPE].
/// Settle request `id` and prove its reports cleared every diagnostic for `uri`.
async fn settles_cleared(h: &mut Harness, id: i64, uri: &str, why: &str) {
    let reports = settled(h, id).await;
    assert!(
        reports
            .iter()
            .any(|p| p["uri"] == uri && p["diagnostics"] == json!([])),
        "{why}: {reports:?}"
    );
}

async fn settled(h: &mut Harness, id: i64) -> Vec<Value> {
    h.send(&Message::request(
        RequestId::Number(id),
        "textDocument/documentSymbol",
        json!({"textDocument":{"uri":"untitled:barrier"}}),
    ))
    .await;
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        let (mut reports, mut answered) = (Vec::new(), false);
        while !answered || h.checking {
            let message = h.read_message().await;
            answered |= message.id == Some(RequestId::Number(id));
            if message.method.as_deref() == Some("textDocument/publishDiagnostics") {
                reports.push(message.params.expect("diagnostics"));
            }
        }
        reports
    })
    .await
    .expect("scope analysis responds")
}

/// Start a server and open `source` at `uri`; `label` names the awaited
/// report, so a missing publication fails with it.
async fn started_open(
    uri: &str,
    source: &str,
    label: &str,
) -> Result<(Harness, Value), Box<dyn std::error::Error>> {
    let mut h = Harness::start();
    let report = h.open_at(uri, source).await.params.ok_or(label)?;
    Ok((h, report))
}

/// LSP `DiagnosticSeverity` numbers the opened-file assertions compare.
const WARNING: u8 = 2;
const INFORMATION: u8 = 3;

/// Open `source` at `uri`; its first diagnostic must be `code` at `severity` on
/// `line` carrying `message`.
async fn assert_opened_first(
    uri: &str,
    source: &str,
    code: &str,
    severity: u8,
    line: u32,
    message: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let (h, report) = started_open(uri, source, "missing diagnostics").await?;
    assert_first(&report, code, severity, line, message);
    h.shutdown_and_exit().await;
    Ok(())
}

/// The report's first diagnostic is `code` at `severity` on `line` saying `message`.
fn assert_first(report: &Value, code: &str, severity: u8, line: u32, message: &str) {
    assert_at(report, "/diagnostics/0/code", code);
    assert_at(report, "/diagnostics/0/severity", severity);
    assert_at(report, "/diagnostics/0/range/start/line", line);
    assert_at(report, "/diagnostics/0/message", message);
}
