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

/// A library has a manifest of its own, and two programs list its folder as a source root. A project that does not list it stays out.
#[tokio::test]
async fn references_from_a_library_reach_every_program_built_on_it() -> Fallible<()> {
    let fixture = ProjectFixture::new("osp")?;
    std::fs::create_dir_all(fixture.root.join(".git"))?;
    let library = project(
        &fixture,
        "lib",
        "source_roots = [\".\"]\ndefault_namespace = \"lib\"",
        ("shared.osp", LIBRARY),
    )?;
    let mut expected = vec![(library.clone(), 0, 3)];
    for name in ["app", "examples/deep"] {
        let lib = if name == "app" { "../lib" } else { "../../lib" };
        let settings = format!(
            "source_roots = [\"{lib}\", \".\"]\ndefault_namespace = \"main\"\nentry = \"main.osp\""
        );
        expected.push((
            project(&fixture, name, &settings, ("main.osp", PROGRAM))?,
            0,
            18,
        ));
    }
    let alone = "source_roots = [\".\"]\ndefault_namespace = \"alone\"";
    let _alone = project(&fixture, "alone", alone, ("other.osp", LIBRARY))?;
    expected.sort();
    let mut h = Harness::start();
    drop(h.open_at(&library, LIBRARY).await);
    assert_eq!(uses(&mut h, &library, 3).await, expected);
    h.shutdown_and_exit().await;
    Ok(())
}
