//! What a burst of saves costs the server (#384): counted in manifest lookups
//! and project analyses, never in time. Implements [LSP-DIAGNOSTICS-SCOPE].

use super::features::sweep_uri;
use super::*;
use std::path::{Path, PathBuf};

const PROJECTS: usize = 12;
const FILES: usize = 4;

/// `PROJECTS` projects of `FILES` library files each, project 0 also listing
/// project 1's sources.
fn workspace(label: &str) -> std::io::Result<PathBuf> {
    let root = crate::testkit::scratch_dir(label)?;
    for project in 0..PROJECTS {
        let folder = root.join(format!("p{project}"));
        std::fs::create_dir_all(folder.join("src"))?;
        let shared = if project == 0 { ", \"../p1/src\"" } else { "" };
        std::fs::write(
            folder.join("osprey.toml"),
            format!("[project]\nsource_roots = [\"src\"{shared}]\n"),
        )?;
        for file in 0..FILES {
            std::fs::write(source(&root, project, file), text(project, file, 1))?;
        }
    }
    Ok(root)
}

fn source(root: &Path, project: usize, file: usize) -> PathBuf {
    root.join(format!("p{project}/src/f{file}.osp"))
}

fn text(project: usize, file: usize, value: usize) -> String {
    format!("namespace app;\nfn p{project}f{file}() = {value}\n")
}

/// Start a server on `root` and wait for its first sweep.
async fn swept(root: &Path) -> Result<Harness, Box<dyn std::error::Error>> {
    let mut h = Harness::start();
    let folder = json!({"rootUri": sweep_uri(root)?});
    drop(h.request(800, "initialize", with_progress(folder)).await);
    h.notify("initialized", json!({})).await;
    let first = settled(&mut h, 801).await;
    assert_eq!(
        reported(&first).len(),
        PROJECTS * (FILES + 1),
        "every source and manifest: {first:?}"
    );
    Ok(h)
}

fn reported(reports: &[Value]) -> std::collections::BTreeSet<String> {
    let uris = reports.iter().filter_map(|report| report["uri"].as_str());
    uris.map(String::from).collect()
}

async fn changed(h: &mut Harness, paths: &[PathBuf]) -> Result<(), Box<dyn std::error::Error>> {
    let changes = paths
        .iter()
        .map(|path| Ok(json!({"uri": sweep_uri(path)?, "type": 2})))
        .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
    h.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": changes }),
    )
    .await;
    Ok(())
}

/// A batch naming every file of three projects looks each folder's manifest up
/// once, not once per changed file and tracked document, and re-checks exactly
/// the projects that list a changed file.
#[tokio::test]
async fn a_batch_of_changes_finds_each_manifest_once() -> Result<(), Box<dyn std::error::Error>> {
    let root = workspace("change_batch")?;
    let mut h = swept(&root).await?;
    let before = h.engine.project_cache.lookups();
    let files = |projects: &[usize]| {
        let all = projects
            .iter()
            .flat_map(|p| (0..FILES).map(move |f| (*p, f)));
        all.map(|(p, f)| source(&root, p, f)).collect::<Vec<_>>()
    };
    changed(&mut h, &files(&[1, 2, 3])).await?;
    let reports = settled(&mut h, 802).await;
    let lookups = h.engine.project_cache.lookups() - before;
    let expected = files(&[0, 1, 2, 3])
        .into_iter()
        .map(|path| sweep_uri(&path))
        .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
    assert_eq!(reported(&reports), expected, "the projects to re-check");
    // Each project's folder and its `src`, and the folders above them all.
    let folders = 2 * PROJECTS + root.ancestors().count();
    assert!(
        lookups <= folders,
        "{lookups} folders searched for a manifest, of {folders}"
    );
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// Twenty quick saves of one file are checked once they stop, not once each,
/// and what is published is the last save.
#[tokio::test]
async fn a_burst_of_saves_is_checked_when_it_settles() -> Result<(), Box<dyn std::error::Error>> {
    const SAVES: usize = 20;
    let root = workspace("save_burst")?;
    let file = source(&root, 2, 0);
    let mut h = swept(&root).await?;
    for open in [false, true] {
        if open {
            drop(
                h.open_at(&sweep_uri(&source(&root, 2, 1))?, &text(2, 1, 1))
                    .await,
            );
            drop(settled(&mut h, 803).await);
        }
        let before = h.engine.project_cache.analyses();
        for save in 0..SAVES {
            std::fs::write(&file, text(2, 0, 10 + save))?;
            changed(&mut h, std::slice::from_ref(&file)).await?;
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        std::fs::write(&file, "namespace app;\nfn broken() = missing\n")?;
        changed(&mut h, std::slice::from_ref(&file)).await?;
        let reports = settled(&mut h, 804).await;
        let analyses = h.engine.project_cache.analyses() - before;
        let uri = sweep_uri(&file)?;
        let last = reports.iter().rev().find(|report| report["uri"] == uri);
        assert!(format!("{last:?}").contains("missing"), "{reports:?}");
        assert!(
            analyses <= 4,
            "{analyses} analyses for one burst, a file open: {open}"
        );
        std::fs::write(&file, text(2, 0, 1))?;
        changed(&mut h, std::slice::from_ref(&file)).await?;
        drop(settled(&mut h, 805).await);
    }
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// A full workspace refresh re-checks every document once and drops any
/// pending burst, so held open and closed files are never published twice.
#[tokio::test]
async fn a_full_refresh_clears_a_pending_burst_instead_of_rechecking_it(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = workspace("refresh_clears_burst")?;
    let mut h = swept(&root).await?;
    let (closed, open) = (source(&root, 2, 0), source(&root, 2, 1));
    let (closed_uri, open_uri) = (sweep_uri(&closed)?, sweep_uri(&open)?);
    drop(h.open_at(&open_uri, &text(2, 1, 1)).await);
    drop(settled(&mut h, 806).await);
    std::fs::write(&closed, text(2, 0, 99))?;
    changed(&mut h, std::slice::from_ref(&closed)).await?;
    let cfg = json!({"settings": {"osprey": {}}});
    h.notify("workspace/didChangeConfiguration", cfg).await;
    let reports = settled(&mut h, 807).await;
    for uri in [&closed_uri, &open_uri] {
        let count = reports.iter().filter(|r| r["uri"] == *uri).count();
        assert_eq!(count, 1, "{uri} published {count} times after refresh");
    }
    h.shutdown_and_exit().await;
    std::fs::remove_dir_all(root)?;
    Ok(())
}
