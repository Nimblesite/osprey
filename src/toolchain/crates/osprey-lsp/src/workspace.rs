//! The project a document belongs to.
//!
//! URI/path conversion and project-root discovery are shared by the editor's
//! live source snapshots and diagnostic mapping. Implements [LSP-WORKSPACE].

use std::path::{Path, PathBuf};

use crate::inferred::Typed;
use osprey_ast::Program;
use osprey_project::SourceFile;
use std::sync::Arc;

/// A project file other than the one under the cursor.
#[derive(Debug, Clone)]
pub(crate) struct Sibling {
    /// The file's `file://` URI, for locations sent back to the editor.
    pub(crate) uri: String,
    /// Its text and syntax, shared with the project that lists it.
    pub(crate) file: Arc<SourceFile>,
}

impl std::ops::Deref for Sibling {
    type Target = SourceFile;

    fn deref(&self) -> &SourceFile {
        &self.file
    }
}

pub(crate) use osprey_project::project_root;

/// Whether `uri` names a project manifest.
pub(crate) fn is_manifest(uri: &lspkit::vfs::DocumentUri) -> bool {
    file_path(uri.as_str()).is_some_and(|path| path.ends_with("osprey.toml"))
}

/// How many ancestors are searched for neighbouring projects outside a repository.
const NEIGHBOUR_DEPTH: usize = 4;

/// Directories that never hold a project's manifest: build output, installed
/// packages and hidden tool folders ([ANALYZER-PERF-LSP], #384).
const UNSEARCHED: [&str; 9] = [
    "target",
    "node_modules",
    "build",
    "dist",
    "_site",
    ".git",
    ".lake",
    "__pycache__",
    ".venv",
];

/// The roots of every project `file` belongs to, nearest first: the enclosing
/// manifest's when its source roots list the file, else every project in the
/// enclosing repository whose source roots reach it (`source_roots =
/// ["../../hosts/kit/app", "."]`). A shared source root has no manifest of its
/// own, so a feature answering from the enclosing manifest alone saw an empty
/// project, and a search of nearby folders only missed the deeper projects
/// that include it. Implements [LSP-WORKSPACE].
#[must_use]
pub(crate) fn project_roots(file: &Path) -> Vec<PathBuf> {
    // A manifest that cannot be read still owns the file: its errors are the
    // diagnostics the editor must show.
    if let Some(root) =
        project_root(file).filter(|root| osprey_project::lists_source(root, file) != Some(false))
    {
        return vec![root];
    }
    including_roots(file)
}

/// The roots of every project in the enclosing repository whose source roots
/// reach `file`, nearest first. Implements [LSP-WORKSPACE].
#[must_use]
pub(crate) fn including_roots(file: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(top) = repository(file) {
        manifests_within(&top, &mut roots);
    } else {
        let folders = file.parent().into_iter().flat_map(Path::ancestors);
        for folder in folders.take(NEIGHBOUR_DEPTH) {
            roots.extend(manifests_under(folder));
        }
    }
    roots.retain(|root| osprey_project::lists_source(root, file) == Some(true));
    roots.sort_by_key(|root| (std::cmp::Reverse(shared_depth(root, file)), root.clone()));
    roots.dedup();
    roots
}

/// Whether `file` is stock Dart that no project owns: a `.dart` file of a
/// `pubspec.yaml` package, run with the Dart or Flutter SDK, with no
/// `// osprey:` directive of its own. The editor leaves it alone (#766, #845).
pub(crate) fn stock_dart(file: &Path, source: &str) -> bool {
    let file = file_path(&file.to_string_lossy()).unwrap_or_else(|| file.to_path_buf());
    file.extension().is_some_and(|ext| ext == "dart")
        && !has_osprey_dart_directive(source)
        && file
            .ancestors()
            .skip(1)
            .any(|folder| folder.join("pubspec.yaml").is_file())
}

fn has_osprey_dart_directive(source: &str) -> bool {
    source.trim_start_matches('\u{feff}').lines().any(|line| {
        line.trim_start()
            .strip_prefix("//")
            .is_some_and(|comment| comment.trim_start().starts_with("osprey:"))
    })
}

/// The enclosing repository's root, whose projects are the file's candidates.
pub(crate) fn repository(file: &Path) -> Option<PathBuf> {
    file.parent()
        .into_iter()
        .flat_map(Path::ancestors)
        .find(|folder| folder.join(".git").exists())
        .map(Path::to_path_buf)
}

/// The child directories of `directory` holding a manifest.
fn manifests_under(directory: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|child| child.join("osprey.toml").is_file())
        .collect()
}

/// How many leading path components `root` shares with `file`: the nearest
/// project shares the most.
fn shared_depth(root: &Path, file: &Path) -> usize {
    root.components()
        .zip(file.components())
        .take_while(|(left, right)| left == right)
        .count()
}

/// Every folder under `directory` (itself included) holding a manifest.
fn manifests_within(directory: &Path, found: &mut Vec<PathBuf>) {
    if directory.join("osprey.toml").is_file() {
        found.push(directory.to_path_buf());
    }
    for child in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let name = child.file_name();
        let name = name.to_string_lossy();
        let searched = !name.starts_with('.') && !UNSEARCHED.contains(&name.as_ref());
        if searched && child.file_type().is_ok_and(|kind| kind.is_dir()) {
            manifests_within(&child.path(), found);
        }
    }
}

pub(crate) use osprey_project::paths::lexical;

/// Whether two paths name the same file, resolving `..` and symlinks when the
/// filesystem can. A path that cannot be canonicalized (an unsaved buffer)
/// compares literally rather than erroring.
#[must_use]
pub(crate) fn same_path(left: &Path, right: &Path) -> bool {
    left == right || names(left)(right)
}

/// [`same_path`] for many candidates: `path` itself is resolved once.
pub(crate) fn names(path: &Path) -> impl Fn(&Path) -> bool + use<> {
    let resolved = osprey_project::paths::canonical_or_given(path);
    move |other| resolved == osprey_project::paths::canonical_or_given(other)
}

/// The filesystem path a `file://` URI names, percent-decoded.
#[must_use]
pub(crate) fn file_path(uri: &str) -> Option<PathBuf> {
    let encoded = uri.strip_prefix("file://")?;
    let decoded = percent_decode(encoded)?;
    #[cfg(windows)]
    let decoded = decoded
        .strip_prefix('/')
        .filter(|path| path.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(&decoded)
        .to_string();
    Some(PathBuf::from(decoded))
}

/// The percent-encoded URI for an absolute UTF-8 path, including spaces and
/// non-ASCII names. Unrepresentable paths have no editor location.
#[must_use]
pub(crate) fn uri_of(path: &Path) -> Option<String> {
    lspkit_server::uri::path_to_uri(path).ok()
}

fn percent_decode(encoded: &str) -> Option<String> {
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let high = hex(*bytes.get(index.saturating_add(1))?)?;
            let low = hex(*bytes.get(index.saturating_add(2))?)?;
            decoded.push((high << 4) | low);
            index = index.saturating_add(3);
        } else {
            decoded.push(byte);
            index = index.saturating_add(1);
        }
    }
    String::from_utf8(decoded).ok()
}

const fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_round_trips_through_a_path_including_escapes() {
        let path = file_path("file:///tmp/my%20app/main.osp").expect("path");
        assert_eq!(path, PathBuf::from("/tmp/my app/main.osp"));
        let (plain, uri, escaped) = if cfg!(windows) {
            (
                "C:\\tmp\\a.osp",
                "file:///C:/tmp/a.osp",
                "C:\\tmp\\my app\\#λ(main).osp",
            )
        } else {
            (
                "/tmp/a.osp",
                "file:///tmp/a.osp",
                "/tmp/my app/#λ(main).osp",
            )
        };
        assert_eq!(uri_of(Path::new(plain)).as_deref(), Some(uri));
        let escaped = PathBuf::from(escaped);
        assert_eq!(
            uri_of(&escaped).as_deref().and_then(file_path),
            Some(escaped)
        );
        // A non-file scheme and a truncated escape are refused, not guessed.
        assert!(file_path("untitled:Untitled-1").is_none());
        assert!(file_path("file:///a%2").is_none());
    }

    #[test]
    fn a_file_under_no_manifest_has_no_siblings() {
        // The standalone case must stay free: no project, no work, no answers
        // invented from files that are not part of any program.
        assert!(crate::test_support::view("file:///nonexistent/scratch.osp")
            .siblings
            .is_empty());
        assert!(crate::test_support::view("untitled:Untitled-1")
            .siblings
            .is_empty());
        assert!(project_root(Path::new("/nonexistent/scratch.osp")).is_none());
    }
}

/// A feature request's live project inputs; standalone documents use defaults.
#[derive(Debug, Default)]
pub(crate) struct View {
    pub(crate) siblings: Vec<Sibling>,
    pub(crate) current: Option<Arc<SourceFile>>,
    pub(crate) configured: Option<osprey_syntax::Flavor>,
    /// The project's analysis, when the feature displays checked types.
    pub(crate) checked: Option<Arc<crate::project_cache::Checked>>,
}

impl View {
    pub(crate) fn flavor(&self, path: &str, text: &str) -> osprey_syntax::Flavor {
        match osprey_syntax::resolve_flavor(self.configured, path, text) {
            Ok(flavor) => flavor,
            Err(_) => osprey_syntax::Flavor::Default,
        }
    }

    /// `program` — the open document with `text` — with the project's types
    /// when `text` is what the project was checked with ([LSP-HOVER-PROJECT]).
    /// A document outside any project that declares a namespace or module is
    /// assembled on its own, as the CLI checks it, so a qualified call
    /// (`Percent::scale`) resolves (#700).
    pub(crate) fn typed<'a>(&self, path: &str, text: &str, program: &'a Program) -> Typed<'a> {
        let current = self.current.as_ref().filter(|file| file.source == text);
        let project = match current {
            Some(file) => self.placed(&file.path),
            None if self.checked.is_none() => {
                crate::inferred::Inferred::standalone(path, text, self.flavor(path, text), program)
            }
            None => None,
        };
        Typed { program, project }
    }

    /// A sibling's program with the project's types.
    pub(crate) fn typed_sibling<'a>(&self, sibling: &'a Sibling) -> Typed<'a> {
        Typed {
            program: &sibling.program,
            project: file_path(&sibling.uri).and_then(|path| self.placed(&path)),
        }
    }

    fn placed(&self, path: &Path) -> Option<crate::inferred::Inferred> {
        self.checked.as_ref()?.inferred(path)
    }

    pub(crate) fn program(&self, path: &str, text: &str) -> Program {
        self.parsed(path, text).program
    }

    pub(crate) fn parsed(&self, path: &str, text: &str) -> osprey_syntax::Parsed {
        match self.current.as_ref().filter(|file| file.source == text) {
            Some(file) => osprey_syntax::Parsed {
                program: file.program.clone(),
                errors: Vec::new(),
                flavor: file.flavor,
            },
            None => osprey_syntax::parse_program_with_flavor(text, self.flavor(path, text)),
        }
    }
}
