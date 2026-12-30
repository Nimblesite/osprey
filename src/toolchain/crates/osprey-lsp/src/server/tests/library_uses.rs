//! Uses of a library's names in the programs built on it [LSP-WORKSPACE].

use super::*;

use crate::test_support::ProjectFixture;

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

const LIBRARY: &str = "fn shared(x) = x\n";
const PROGRAM: &str = "fn main() = print(shared(\"x\"))\n";

/// A folder with a manifest and one source file. Answers the file's URI.
fn project(
    fixture: &ProjectFixture,
    folder: &str,
    settings: &str,
    file: (&str, &str),
) -> Fallible<String> {
    let folder = fixture.root.join(folder);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(
        folder.join("osprey.toml"),
        format!("[project]\n{settings}\n"),
    )?;
    std::fs::write(folder.join(file.0), file.1)?;
    Ok(lspkit_server::uri::path_to_uri(&folder.join(file.0))?)
}

/// The `(uri, line, column)` of every reference to the word at `line` and `column` of `uri`.
async fn uses(h: &mut Harness, uri: &str, column: u32) -> Vec<(String, u64, u64)> {
    let params = json!({"textDocument":{"uri":uri},"position":{"line":0,"character":column},"context":{"includeDeclaration":true}});
    let reply = h.request(970, "textDocument/references", params).await;
    let place = |at: &Value| {
        let start = at.pointer("/range/start")?;
        let uri = at.get("uri")?.as_str()?.to_owned();
        Some((
            uri,
            start.get("line")?.as_u64()?,
            start.get("character")?.as_u64()?,
        ))
    };
    let found = reply.result.as_ref().and_then(Value::as_array);
    let mut found: Vec<_> = found.into_iter().flatten().filter_map(place).collect();
    found.sort();
    found
}

/// A library with a manifest of its own.
fn library(fixture: &ProjectFixture, name: &str) -> Fallible<String> {
    let settings = format!("source_roots = [\".\"]\ndefault_namespace = \"{name}\"");
    project(fixture, name, &settings, ("shared.osp", LIBRARY))
}

/// A program in `folder` that lists the library's folder, `lib`, as a source root.
fn program(fixture: &ProjectFixture, folder: &str, lib: &str) -> Fallible<String> {
    let settings = format!(
        "source_roots = [\"{lib}\", \".\"]\ndefault_namespace = \"main\"\nentry = \"main.osp\""
    );
    project(fixture, folder, &settings, ("main.osp", PROGRAM))
}

/// Two programs list the library's folder as a source root. A project that does not list it stays out.
#[tokio::test]
async fn references_from_a_library_reach_every_program_built_on_it() -> Fallible<()> {
    let fixture = ProjectFixture::new("osp")?;
    std::fs::create_dir_all(fixture.root.join(".git"))?;
    let shared = library(&fixture, "lib")?;
    let _alone = library(&fixture, "alone")?;
    let expected = [
        (program(&fixture, "app", "../lib")?, 0, 18),
        (program(&fixture, "examples/deep", "../../lib")?, 0, 18),
        (shared.clone(), 0, 3),
    ];
    let mut h = Harness::start();
    drop(h.open_at(&shared, LIBRARY).await);
    assert_eq!(uses(&mut h, &shared, 3).await, expected);
    h.shutdown_and_exit().await;
    Ok(())
}
