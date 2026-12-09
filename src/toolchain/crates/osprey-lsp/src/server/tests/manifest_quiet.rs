//! A project's own `osprey.toml` switches its editor diagnostics off.

use super::*;

const BROKEN: &str = "fn broken() { missing }\n";

/// `[analysis] diagnostics = false` silences the project's files, open or not,
/// while `true` and a folder with no manifest keep reporting.
/// Implements [LSP-DIAGNOSTICS-MANIFEST].
#[tokio::test]
async fn manifest_switches_project_diagnostics_off() -> Result<(), Box<dyn std::error::Error>> {
    let root = crate::testkit::scratch_dir("manifest-quiet")?;
    for (folder, manifest) in [
        ("quiet", Some("false")),
        ("loud", Some("true")),
        ("plain", None),
    ] {
        std::fs::create_dir_all(root.join(folder))?;
        std::fs::write(root.join(folder).join("bad.osp"), BROKEN)?;
        if let Some(enabled) = manifest {
            let text =
                format!("[project]\nname = \"{folder}\"\n\n[analysis]\ndiagnostics = {enabled}\n");
            std::fs::write(root.join(folder).join("osprey.toml"), text)?;
        }
    }
    let uri =
        |folder: &str| crate::workspace::uri_of(&root.join(folder).join("bad.osp")).expect("uri");
    let reported = |reports: &[Value], folder: &str| {
        reports.iter().any(|p| {
            p["uri"] == uri(folder) && p["diagnostics"].as_array().is_some_and(|d| !d.is_empty())
        })
    };
    let mut h = Harness::start();
    drop(h
        .request(
            500,
            "initialize",
            with_progress(json!({"workspaceFolders": [{"uri": crate::workspace::uri_of(&root), "name": "repo"}]})),
        )
        .await);
    h.notify("initialized", json!({})).await;
    let reports = settled(&mut h, 501).await;
    assert!(
        reported(&reports, "loud"),
        "diagnostics = true reports: {reports:?}"
    );
    assert!(
        reported(&reports, "plain"),
        "no manifest reports: {reports:?}"
    );
    assert!(
        !reported(&reports, "quiet"),
        "diagnostics = false is quiet: {reports:?}"
    );
    let opened = json!({"textDocument":{"uri":uri("quiet"),"languageId":"osprey","version":1,"text":BROKEN}});
    h.notify("textDocument/didOpen", opened).await;
    let reports = settled(&mut h, 502).await;
    assert!(
        !reported(&reports, "quiet"),
        "an open file stays quiet: {reports:?}"
    );
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}
