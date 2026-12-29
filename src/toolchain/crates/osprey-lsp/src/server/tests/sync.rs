use super::*;

#[tokio::test]
async fn initialize_and_shutdown_round_trip_with_capabilities() {
    // Pins the framed request path in [LSP-TRANSPORT], [LSP-LIFECYCLE],
    // [LSP-CAPABILITIES], and the fixed UTF-16 wire choice in
    // [LSP-ENCODING].
    let mut h = Harness::start();
    let init = h.request(1, "initialize", json!({})).await;
    assert_eq!(init.id, Some(RequestId::Number(1)));
    let result = init.result.expect("initialize result");
    assert_at(&result, "/capabilities/positionEncoding", "utf-16");
    assert_at(&result, "/capabilities/hoverProvider", true);
    assert_at(&result, "/capabilities/definitionProvider", true);
    assert_at(&result, "/serverInfo/name", "osprey-lsp");
    let shutdown = h.request(2, "shutdown", Value::Null).await;
    assert_eq!(shutdown.id, Some(RequestId::Number(2)));
    assert!(is_null_result(&shutdown), "shutdown -> null: {shutdown:?}");
    h.shutdown_and_exit().await;
}

#[tokio::test]
async fn did_open_publishes_warnings_then_errors_on_change() {
    // Document synchronization drives compiler diagnostics.
    // [LSP-LIFECYCLE], [LSP-DIAGNOSTICS]
    let mut h = Harness::start();
    let opened = h.open(SRC).await;
    assert_eq!(
        opened.method.as_deref(),
        Some("textDocument/publishDiagnostics")
    );
    let params = opened.params.expect("diagnostics params");
    assert_at(&params, "/uri", URI);
    let expected: Vec<_> = [
        "The type `int` on parameter `a` of `add` is not needed because Osprey already infers it. Remove it.",
        "The type `int` on parameter `b` of `add` is not needed because Osprey already infers it. Remove it.",
    ]
    .into_iter()
    .zip([(8, 13), (16, 21)])
    .map(|(message, (start, end))| {
        json!({
            "code": "redundant-annotation",
            "message": message,
            "range": {
                "start": { "line": 0, "character": start },
                "end": { "line": 0, "character": end }
            },
            "severity": 2,
            "source": "osprey"
        })
    })
    .collect();
    assert_eq!(
        params.pointer("/diagnostics").and_then(Value::as_array),
        Some(&expected),
        "redundant annotations publish precise warnings"
    );
    // The engine now has the open document text.
    assert_eq!(
        h.engine.vfs().text(&DocumentUri::new(URI)).as_deref(),
        Some(SRC)
    );

    // A full-document replacement that no longer parses must publish an error.
    h.notify(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": URI, "version": 2 },
            "contentChanges": [ { "text": "fn main( = \n" } ]
        }),
    )
    .await;
    let broken = h.read_message().await;
    let diags = broken
        .params
        .expect("params")
        .pointer("/diagnostics")
        .and_then(Value::as_array)
        .cloned()
        .expect("diagnostics array");
    let first = diags.first().expect("at least one diagnostic");
    assert_at(first, "/severity", 1);
    assert_at(first, "/source", "osprey");
    h.shutdown_and_exit().await;
}

#[tokio::test]
async fn incremental_change_and_close_update_the_vfs() {
    // Incremental sync and close semantics from [LSP-LIFECYCLE].
    let mut h = Harness::start();
    let _open = h.open("let x = 1\n").await;

    // Incremental edit: insert a digit so the line becomes `let x = 12`.
    h.notify(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": URI, "version": 2 },
            "contentChanges": [ {
                "range": {
                    "start": { "line": 0, "character": 9 },
                    "end": { "line": 0, "character": 9 }
                },
                "text": "2"
            } ]
        }),
    )
    .await;
    let _changed = h.read_message().await;
    assert_eq!(
        h.engine.vfs().text(&DocumentUri::new(URI)).as_deref(),
        Some("let x = 12\n"),
        "incremental edit applied to the buffer"
    );

    h.notify("textDocument/didClose", text_doc(URI)).await;
    // An ordinary request stays behind document updates; shutdown has its own
    // responsive transport path and can bypass busy diagnostics.
    let barrier = h.request(901, "initialize", Value::Null).await;
    assert!(
        barrier.error.is_none(),
        "ordered request succeeds: {barrier:?}"
    );
    let synced = h.request(1, "shutdown", Value::Null).await;
    assert!(is_null_result(&synced));
    assert!(
        h.engine.vfs().text(&DocumentUri::new(URI)).is_none(),
        "closed document is dropped from the vfs"
    );
    h.shutdown_and_exit().await;
}

/// Configured roots, warnings and unsaved buffers use the real framed server.
/// Implements [LSP-DIAGNOSTICS-SCOPE].
#[tokio::test]
async fn diagnostic_scope_initial_roots_unsaved_python_and_workspace_changes(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = crate::testkit::scratch_dir("scope_roots")?;
    let a = root.join("a");
    let b = root.join("b");
    for folder in [&a, &b] {
        std::fs::create_dir_all(folder)?;
    }
    let warning = a.join("warning.ospml");
    let python = b.join("bad.py");
    std::fs::write(&warning, "double : int -> int\ndouble x = x * 2\n")?;
    std::fs::write(
        &python,
        "# osprey: flavor=python\ndef broken():\n    return missing\n",
    )?;
    std::fs::write(a.join("tool.py"), "import sys\n")?;
    let typescript = b.join("bad.ts");
    std::fs::write(
        &typescript,
        "// osprey: flavor=typescript\nfunction broken() {\n  return missing;\n}\n",
    )?;
    std::fs::write(a.join("tool.ts"), "export const x = 1;\n")?;
    let clojure = b.join("bad.clj");
    std::fs::write(&clojure, ";; osprey: flavor=clojure\n(println missing)\n")?;
    std::fs::write(a.join("tool.clj"), "(println missing)\n")?;
    let clojure_uri = uri(&clojure, "Clojure URI")?;
    let typescript_uri = uri(&typescript, "typescript URI")?;
    let warning_uri = uri(&warning, "warning URI")?;
    let python_uri = uri(&python, "python URI")?;
    let a_uri = uri(&a, "a URI")?;
    let b_uri = uri(&b, "b URI")?;
    let mut h = Harness::start();
    drop(h.request(500, "initialize", with_progress(json!({"rootUri":a_uri,"initializationOptions":{"diagnostics":{"scope":"roots","roots":[a,b_uri]}}}))).await);
    h.notify("initialized", json!({})).await;
    let reports = settled(&mut h, 501).await;
    assert!(
        reports.iter().any(|p| p["uri"] == warning_uri
            && p.pointer("/diagnostics/0/code") == Some(&json!("redundant-annotation"))
            && p.pointer("/diagnostics/0/severity") == Some(&json!(2))),
        "unopened warning: {reports:?}"
    );
    assert!(
        reports.iter().any(|p| p["uri"] == python_uri
            && p.pointer("/diagnostics/0/code") == Some(&json!("type-error"))),
        "Python flavor: {reports:?}"
    );
    assert!(
        reports.iter().any(|p| p["uri"] == typescript_uri
            && p.pointer("/diagnostics/0/code") == Some(&json!("type-error"))),
        "TypeScript flavor: {reports:?}"
    );
    assert!(
        reports
            .iter()
            .any(|p| p["uri"] == clojure_uri
                && p.pointer("/diagnostics/0/severity") == Some(&json!(1))),
        "Clojure flavor: {reports:?}"
    );
    for foreign in ["tool.py", "tool.ts", "tool.clj"] {
        assert!(
            !reports
                .iter()
                .any(|p| p["uri"].as_str().is_some_and(|uri| uri.ends_with(foreign))),
            "{foreign}: a file without an Osprey marker stays the editor's own"
        );
    }
    let report = h.open_at(&warning_uri, "double x = x * 2\n").await;
    assert_eq!(
        diagnostics(&report),
        Some(&json!([])),
        "unsaved source wins"
    );
    h.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes":[{"uri":warning_uri,"type":2}]}),
    )
    .await;
    let reports = settled(&mut h, 502).await;
    assert!(
        !reports
            .iter()
            .any(|p| p["uri"] == warning_uri && p["diagnostics"] != json!([])),
        "disk cannot override dirty buffer"
    );
    h.notify("textDocument/didClose", text_doc(&warning_uri))
        .await;
    settled_code(
        &mut h,
        503,
        &warning_uri,
        "redundant-annotation",
        "close restores disk warning",
    )
    .await;
    std::fs::remove_file(&python)?;
    h.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes":[{"uri":python_uri,"type":3}]}),
    )
    .await;
    settles_cleared(&mut h, 504, &python_uri, "deleted finding clears").await;
    scope_disable_and_remove(&mut h, &warning_uri, &a_uri, &b_uri).await;
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}

async fn scope_disable_and_remove(h: &mut Harness, warning_uri: &str, a_uri: &str, b_uri: &str) {
    h.notify(
        "workspace/didChangeConfiguration",
        json!({"settings":{"osprey":{"diagnostics":{"enabled":false}}}}),
    )
    .await;
    settles_cleared(h, 505, warning_uri, "disable clears findings").await;
    h.notify(
        "workspace/didChangeConfiguration",
        json!({"settings":{"osprey":{"diagnostics":{"scope":"repository"}}}}),
    )
    .await;
    let reports = settled(h, 506).await;
    assert!(
        reports
            .iter()
            .any(|p| p["uri"] == warning_uri
                && p.pointer("/diagnostics/0/severity") == Some(&json!(2))),
        "reenable restores warning"
    );
    h.notify(
        "workspace/didChangeWorkspaceFolders",
        json!({"event":{"removed":[{"uri":a_uri}],"added":[{"uri":b_uri}]}}),
    )
    .await;
    settles_cleared(h, 507, warning_uri, "removed workspace clears").await;
}

/// `uri_of` that fails the test named `label` when the path has no URI.
fn uri(path: &std::path::Path, label: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(crate::workspace::uri_of(path).ok_or(label)?)
}

/// A harness initialized over one `folder` workspace, past `initialized`.
async fn workspace_server(id: i64, folder: &str) -> Harness {
    let mut h = Harness::start();
    drop(
        h.request(
            id,
            "initialize",
            with_progress(json!({"workspaceFolders":[{"uri":folder,"name":"repo"}]})),
        )
        .await,
    );
    h.notify("initialized", json!({})).await;
    h
}

/// Wait for `id`'s queued reports; some file `uri` must publish `code`.
async fn settled_code(h: &mut Harness, id: i64, uri: &str, code: &str, because: &str) {
    let reports = settled(h, id).await;
    assert!(
        reports
            .iter()
            .any(|p| p["uri"] == uri && p.pointer("/diagnostics/0/code") == Some(&json!(code))),
        "{because}: {reports:?}"
    );
}

#[tokio::test]
async fn unreadable_closed_source_reports_error_instead_of_clean_file() {
    let root = crate::testkit::scratch_path("unreadable").with_extension("osp");
    std::fs::create_dir_all(&root).expect("directory cannot be read as source");
    let engine = OspreyEngine::new(Vfs::new(ENCODING));
    let uri = DocumentUri::new(crate::workspace::uri_of(&root).expect("URI"));
    let report = engine
        .report(Query::Diagnostics(uri), CancellationToken::new())
        .await
        .expect("report");
    let Report::Diagnostics(diagnostics) = report.data else {
        panic!("expected diagnostics")
    };
    assert_eq!(
        diagnostics
            .first()
            .and_then(|diagnostic| diagnostic.code.as_deref()),
        Some("source-read-error")
    );
    std::fs::remove_dir(root).expect("cleanup");
}

/// Opening a repository subfolder must still check the whole repository.
#[tokio::test]
async fn repository_scope_expands_git_parent_and_initial_open_only_does_not_scan() {
    let root = crate::testkit::scratch_dir("git_scope").expect("repository marker");
    std::fs::create_dir_all(root.join(".git")).expect("repository marker");
    std::fs::create_dir_all(root.join("nested")).expect("workspace folder");
    let file = root.join("outside.osp");
    std::fs::write(&file, "fn outside() { missing }\n").expect("closed source");
    let file_uri = crate::workspace::uri_of(&file).expect("file URI");
    for (id, options, expect_error) in [
        (600, json!({}), true),
        (610, json!({"diagnostics":{"scope":"openFiles"}}), false),
    ] {
        let mut h = Harness::start();
        drop(h.request(id, "initialize", with_progress(json!({"rootUri":crate::workspace::uri_of(&root.join("nested")), "initializationOptions":options}))).await);
        h.notify("initialized", json!({})).await;
        let reports = settled(&mut h, id + 1).await;
        assert_eq!(
            reports.iter().any(|p| p["uri"] == file_uri
                && p.pointer("/diagnostics/0/code") == Some(&json!("type-error"))),
            expect_error,
            "scope: {reports:?}"
        );
        h.shutdown_and_exit().await;
    }
    std::fs::remove_dir_all(root).expect("fixture cleanup");
}

const SWEPT_FILES: usize = 120;

/// The repository sweep follows the same files as the CLI's `git ls-files`
/// gate ([CI-PROGRAMS-COMPILE]): tracked and unignored ones only. Gitignored
/// build output — a bundled package registry — never reaches the editor as
/// phantom errors. Implements [LSP-DIAGNOSTICS-SCOPE].
#[tokio::test]
async fn repository_sweep_skips_files_git_ignores() -> Result<(), Box<dyn std::error::Error>> {
    let root = crate::testkit::scratch_dir("gitignored")?;
    std::fs::create_dir_all(root.join("gen"))?;
    std::fs::write(root.join(".gitignore"), "gen/\n")?;
    std::fs::write(root.join("keep.osp"), "fn kept() { missing }\n")?;
    std::fs::write(root.join("gen/skip.ospml"), "let skipped = also_missing\n")?;
    // A real repository: the sweep asks git which files it tracks or leaves
    // unignored, exactly like the CLI's program gate.
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&root)
        .status()?;
    assert!(init.success(), "git init prepares the fixture");
    let keep_uri = uri(&root.join("keep.osp"), "keep URI")?;
    let skip_uri = uri(&root.join("gen/skip.ospml"), "skip URI")?;
    let folder = uri(&root, "folder URI")?;
    let mut h = workspace_server(620, &folder).await;
    let reports = settled(&mut h, 621).await;
    assert!(
        reports.iter().any(|p| p["uri"] == keep_uri
            && p.pointer("/diagnostics/0/code") == Some(&json!("type-error"))),
        "unignored file still checked: {reports:?}"
    );
    assert!(
        !reports.iter().any(|p| p["uri"] == skip_uri),
        "gitignored file never reported: {reports:?}"
    );
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(&root)?;
    Ok(())
}

/// A hover is answered while the repository sweep is still checking files, so
/// a large workspace never leaves the editor's hover on "Loading…"; the sweep
/// still publishes every file and reports its progress [LSP-DIAGNOSTICS-SCOPE].
#[tokio::test]
async fn requests_are_answered_before_the_workspace_sweep_finishes(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = crate::testkit::scratch_dir("sweep")?;
    for n in 0..SWEPT_FILES {
        std::fs::write(root.join(format!("f{n}.osp")), SRC)?;
    }
    let opened = uri(&root.join("f0.osp"), "opened URI")?;
    let folder = uri(&root, "folder URI")?;
    let mut h = workspace_server(700, &folder).await;
    h.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":opened,"version":1,"text":SRC}}),
    )
    .await;
    h.send(&Message::request(
        RequestId::Number(701),
        "textDocument/hover",
        position_params(&opened, 0, 3),
    ))
    .await;
    let mut published = std::collections::BTreeSet::new();
    let (mut began, mut hover_at) = (false, None);
    loop {
        let message = tokio::time::timeout(std::time::Duration::from_secs(60), h.read_message())
            .await
            .map_err(|elapsed| format!("the sweep reports its end: {elapsed}"))?;
        began |= sweep_progress(&message, "begin");
        if message.id == Some(RequestId::Number(701)) {
            assert_at(
                message.result.as_ref().ok_or("hover result")?,
                "/contents/kind",
                "markdown",
            );
            hover_at = Some(published.len());
        }
        if let Some(uri) = message.params.as_ref().and_then(|p| p["uri"].as_str()) {
            let _ = published.insert(uri.to_string());
        }
        if sweep_progress(&message, "end") {
            break;
        }
    }
    assert!(began, "the sweep reports when it begins");
    let hover_at = hover_at.ok_or("hover answered before the sweep ended")?;
    assert!(
        hover_at < SWEPT_FILES,
        "hover waited for {hover_at} of {SWEPT_FILES} files"
    );
    assert_eq!(
        published.len(),
        SWEPT_FILES,
        "every workspace file is published"
    );
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// A file deleted on disk while its tab stays open is no longer a project
/// file: its diagnostics clear, so the explorer stops painting its folders red.
/// An edit to the orphaned buffer brings them back.
/// Implements [LSP-DIAGNOSTICS-SCOPE].
#[tokio::test]
async fn deleted_open_file_clears_until_edited() -> Result<(), Box<dyn std::error::Error>> {
    let root = crate::testkit::scratch_dir("deleted_open")?;
    let ghost = root.join("ghost.ospml");
    let text = "double : int -> int\ndouble x = x * 2\n";
    std::fs::write(&ghost, text)?;
    let ghost_uri = uri(&ghost, "ghost URI")?;
    let root_uri = uri(&root, "root URI")?;
    let mut h = Harness::start();
    drop(
        h.request(
            600,
            "initialize",
            with_progress(json!({"rootUri":root_uri})),
        )
        .await,
    );
    h.notify("initialized", json!({})).await;
    drop(settled(&mut h, 601).await);
    let opened = h.open_at(&ghost_uri, text).await;
    assert_eq!(
        diagnostics(&opened).and_then(|d| d.pointer("/0/code")),
        Some(&json!("redundant-annotation")),
        "open file reports its warning"
    );
    std::fs::remove_file(&ghost)?;
    let deleted = json!({"changes":[{"uri":ghost_uri,"type":3}]});
    h.notify("workspace/didChangeWatchedFiles", deleted).await;
    settles_cleared(&mut h, 602, &ghost_uri, "deleted open file clears").await;
    let edited =
        json!({"textDocument":{"uri":ghost_uri,"version":2},"contentChanges":[{"text":text}]});
    h.notify("textDocument/didChange", edited).await;
    settled_code(
        &mut h,
        603,
        &ghost_uri,
        "redundant-annotation",
        "editing the orphaned buffer reports again",
    )
    .await;
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}
