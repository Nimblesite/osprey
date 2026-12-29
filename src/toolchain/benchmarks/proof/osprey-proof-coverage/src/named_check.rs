//! [PROOF-GUARD-ASSUMES] A function that a proof names as `path#function`: it has
//! to be one that the file defines, in code that ships. A test, an example, a
//! word in a comment or a call of the function is no such thing.

use crate::gates::read;
use crate::rust_source;
use osprey_ast::{walk_program, AstVisitor, Stmt};
use osprey_code_rules::c_source;
use std::path::{Component, Path};

/// The folders of code that ships in nothing.
const APART: [&str; 5] = ["tests", "examples", "benchmarks", "scripts", "docs"];

/// Whether the shipped file at `path` defines `function`.
///
/// # Errors
/// When the file cannot be read or is not valid Rust.
pub fn defined(repo: &Path, path: &str, function: &str) -> Result<bool, String> {
    if !ships(Path::new(path)) || !repo.join(path).is_file() {
        return Ok(false);
    }
    let text = read(&repo.join(path))?;
    let extension = Path::new(path).extension().and_then(|e| e.to_str());
    Ok(match extension.unwrap_or_default() {
        "c" | "h" => c_source::definitions(&text)
            .iter()
            .any(|one| one.name == function),
        "rs" => rust_source::parse(&text)?
            .functions
            .iter()
            .any(|one| one.name == function || one.name.ends_with(&format!("::{function}"))),
        "osp" | "ospml" => {
            let parsed = osprey_syntax::parse_program_for_path(path, &text);
            let mut found = Found {
                name: function,
                is: false,
            };
            walk_program(&parsed.program, &mut found);
            found.is
        }
        _ => false,
    })
}

/// Whether the file at `path` can ship: inside the repository, and no test.
fn ships(path: &Path) -> bool {
    let folders = path.components().all(|one| match one {
        Component::Normal(name) => !APART.iter().any(|apart| name == *apart),
        _ => false,
    });
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("test");
    folders
        && !stem
            .split(['_', '-', '.'])
            .any(|w| w == "test" || w == "tests")
}

struct Found<'a> {
    name: &'a str,
    is: bool,
}

impl AstVisitor for Found<'_> {
    fn statement(&mut self, statement: &Stmt) {
        self.is |= matches!(statement, Stmt::Function { name, .. } if name == self.name);
    }
}
