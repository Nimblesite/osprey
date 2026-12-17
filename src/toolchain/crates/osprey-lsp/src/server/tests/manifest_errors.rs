//! A broken `osprey.toml` reports its own error, where it is (#598).
//! Implements [LSP-DIAGNOSTICS-MANIFEST-ERRORS].

use super::features::sweep_uri;
use super::*;
use std::path::Path;

const GOOD: &str = "[project]\nname = \"demo\"\nsource_roots = [\"src\"]\n";

/// Each fault: the manifest, the zero-based line it is on, and what it says.
const FAULTS: [(&str, u32, &str); 5] = [
    (
        "[project]\nsource_roots = []\n\n[dependencies]\n\"@osprey/json\" = { epoch = 1, min_release }\n",
        4,
        "min_release",
    ),
    ("[project\nname = \"demo\"\n", 0, "key = value"),
    ("[project]\nsource_roots = []\nname = 3\n", 2, "quoted string"),
    (
        "[project]\nname = \"gone\"\nsource_roots = [\"src\", \"gone\"]\n",
        2,
        "source root `gone`",
    ),
    ("[project]\nsource_roots = ['absent']\n", 1, "source root `absent`"),
];

/// The flavors a project's one source file is written in; `None` has no source.
const SOURCES: [Option<(&str, &str)>; 5] = [
    None,
    Some(("main.osp", "print(\"x\")\n")),
    Some(("main.ospml", "print \"x\"\n")),
    Some(("main.py", "# osprey: flavor=python\nprint(\"x\")\n")),
    Some((
        "main.ts",
        "// osprey: flavor=typescript\nconsole.log(\"x\");\n",
    )),
];

fn write(root: &Path, source: Option<(&str, &str)>) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join("src"))?;
    std::fs::write(root.join("osprey.toml"), GOOD)?;
    source.map_or(Ok(()), |(name, text)| {
        std::fs::write(root.join("src").join(name), text)
    })
}

/// The latest report for `uri`, its diagnostics as (line, message).
fn latest(reports: &[Value], uri: &str) -> Option<Vec<(u64, String)>> {
    let report = reports.iter().rev().find(|report| report["uri"] == uri)?;
    let diagnostics = report["diagnostics"].as_array()?;
    let shown = diagnostics.iter().map(|diagnostic| {
        assert_eq!(diagnostic["severity"], 1, "{diagnostic}");
        assert_eq!(diagnostic["code"], "project-error", "{diagnostic}");
        let line = diagnostic.pointer("/range/start/line");
        let message = diagnostic["message"].as_str().unwrap_or_default();
        (
            line.and_then(Value::as_u64).unwrap_or(u64::MAX),
            message.to_string(),
        )
    });
    Some(shown.collect())
}

/// Save `text` as the manifest and return what it then reports.
async fn saved(h: &mut Harness, manifest: &Path, text: &str) -> Vec<(u64, String)> {
    let uri = sweep_uri(manifest).expect("uri");
    std::fs::write(manifest, text).expect("write the manifest");
    let changes = json!({"changes": [{"uri": uri, "type": 2}]});
    h.notify("workspace/didChangeWatchedFiles", changes).await;
    let reports = settled(h, 902).await;
    latest(&reports, &uri).unwrap_or_else(|| panic!("{uri} never reported: {reports:?}"))
}

fn assert_fault(found: &[(u64, String)], line: u32, needle: &str) {
    let [(at, message)] = found else {
        panic!("one error about {needle} expected: {found:?}");
    };
    assert_eq!(*at, u64::from(line), "{message}");
    assert!(message.contains(needle), "{message}");
}

/// Every fault appears on the manifest at its line as it is saved, clears when
/// it is fixed and returns when it breaks again, with no file open, whatever
/// the project's sources are, and beside a healthy project that stays clean.
#[tokio::test]
async fn a_broken_manifest_reports_on_itself() -> Result<(), Box<dyn std::error::Error>> {
    for source in SOURCES {
        let root = crate::testkit::scratch_dir("manifest_errors")?;
        let (broken, healthy) = (root.join("broken"), root.join("healthy"));
        write(&broken, source)?;
        write(&healthy, source)?;
        let manifest = broken.join("osprey.toml");
        let (first, line, needle) = FAULTS[0];
        std::fs::write(&manifest, first)?;
        let mut h = Harness::start();
        let folder = json!({"rootUri": sweep_uri(&root)?});
        drop(h.request(900, "initialize", with_progress(folder)).await);
        h.notify("initialized", json!({})).await;
        let swept = settled(&mut h, 901).await;
        let found = latest(&swept, &sweep_uri(&manifest)?).expect("the sweep reports it");
        assert_fault(&found, line, needle);
        let clean = latest(&swept, &sweep_uri(&healthy.join("osprey.toml"))?);
        assert_eq!(clean, Some(Vec::new()), "a healthy manifest");
        for (text, line, needle) in FAULTS {
            assert_eq!(saved(&mut h, &manifest, GOOD).await, Vec::new(), "{needle}");
            assert_fault(&saved(&mut h, &manifest, text).await, line, needle);
        }
        // Creating the missing folder's first file clears the error.
        let (text, line, needle) = FAULTS[3];
        assert_fault(&saved(&mut h, &manifest, text).await, line, needle);
        std::fs::create_dir_all(broken.join("gone"))?;
        let made = broken.join("gone/made.osp");
        std::fs::write(&made, "fn made() = 1\n")?;
        let changes = json!({"changes": [{"uri": sweep_uri(&made)?, "type": 1}]});
        h.notify("workspace/didChangeWatchedFiles", changes).await;
        let reports = settled(&mut h, 903).await;
        let found = latest(&reports, &sweep_uri(&manifest)?);
        assert_eq!(found, Some(Vec::new()), "the folder exists now");
        h.shutdown_and_exit().await;
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

/// With `openFiles` nothing is swept, but opening a source of the project still
/// puts the error on the manifest; a manifest excluded by a glob stays quiet.
#[tokio::test]
async fn an_open_source_reports_its_broken_manifest() -> Result<(), Box<dyn std::error::Error>> {
    for (exclude, reported) in [(json!([]), true), (json!(["**/osprey.toml"]), false)] {
        let root = crate::testkit::scratch_dir("manifest_open")?;
        write(&root, SOURCES[1])?;
        let manifest = root.join("osprey.toml");
        let (text, line, needle) = FAULTS[0];
        std::fs::write(&manifest, text)?;
        let mut h = Harness::start();
        let options =
            json!({"osprey": {"diagnostics": {"scope": "openFiles", "exclude": exclude}}});
        let params = json!({"rootUri": sweep_uri(&root)?, "initializationOptions": options});
        drop(h.request(910, "initialize", with_progress(params)).await);
        h.notify("initialized", json!({})).await;
        drop(settled(&mut h, 911).await);
        let main = sweep_uri(&root.join("src/main.osp"))?;
        let opened = json!({"textDocument": {"uri": main, "languageId": "osprey", "version": 1, "text": "print(\"x\")\n"}});
        h.notify("textDocument/didOpen", opened).await;
        let found = latest(&settled(&mut h, 912).await, &sweep_uri(&manifest)?);
        match (reported, found) {
            (true, Some(found)) => assert_fault(&found, line, needle),
            (false, None) => {}
            (_, found) => panic!("reported {found:?}, expected {reported}"),
        }
        h.shutdown_and_exit().await;
        std::fs::remove_dir_all(root)?;
    }
    Ok(())
}

/// Replace an open manifest buffer without saving to disk and return its diagnostics.
async fn edited(
    h: &mut Harness,
    uri: &str,
    version: i64,
    text: &str,
    barrier: i64,
) -> Vec<(u64, String)> {
    let params = json!({
        "textDocument": {"uri": uri, "version": version},
        "contentChanges": [{"text": text}],
    });
    h.notify("textDocument/didChange", params).await;
    let reports = settled(h, barrier).await;
    latest(&reports, uri).unwrap_or_else(|| panic!("{uri} never reported: {reports:?}"))
}

/// Unsaved `didChange` edits to an open `osprey.toml` diagnose the live buffer
/// (both syntax errors and missing `source_roots`), clear when fixed before
/// saving, and revert to the on-disk file when closed without saving (#598).
#[tokio::test]
async fn an_unsaved_manifest_edit_reports_on_its_own_buffer(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = crate::testkit::scratch_dir("manifest_unsaved")?;
    write(&root, SOURCES[1])?;
    let manifest = root.join("osprey.toml");
    let uri = sweep_uri(&manifest)?;
    let mut h = Harness::start();
    let folder = json!({"rootUri": sweep_uri(&root)?});
    drop(h.request(920, "initialize", with_progress(folder)).await);
    h.notify("initialized", json!({})).await;
    assert_eq!(latest(&settled(&mut h, 921).await, &uri), Some(Vec::new()));
    drop(h.open_at(&uri, GOOD).await);
    drop(settled(&mut h, 922).await);
    let mut version = 2;
    for (text, line, needle) in FAULTS {
        let found = edited(&mut h, &uri, version, text, 920 + version).await;
        assert_eq!(std::fs::read_to_string(&manifest)?, GOOD);
        assert_fault(&found, line, needle);
        version += 1;
        let cleared = edited(&mut h, &uri, version, GOOD, 920 + version).await;
        assert_eq!(cleared, Vec::new(), "fixing {needle} in memory clears it");
        version += 1;
    }
    let (broken_text, line, needle) = FAULTS[0];
    assert_fault(
        &edited(&mut h, &uri, version, broken_text, 940).await,
        line,
        needle,
    );
    h.notify("textDocument/didClose", text_doc(&uri)).await;
    assert_eq!(latest(&settled(&mut h, 941).await, &uri), Some(Vec::new()));
    // Reverse: broken on disk, fixed in memory, reverts to broken on close.
    assert_fault(&saved(&mut h, &manifest, broken_text).await, line, needle);
    drop(h.open_at(&uri, broken_text).await);
    drop(settled(&mut h, 942).await);
    assert_eq!(edited(&mut h, &uri, 2, GOOD, 943).await, Vec::new());
    h.notify("textDocument/didClose", text_doc(&uri)).await;
    let reverted = latest(&settled(&mut h, 944).await, &uri).expect("reverted");
    assert_fault(&reverted, line, needle);
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}
