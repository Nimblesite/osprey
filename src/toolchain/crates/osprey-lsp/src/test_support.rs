//! Test-only helpers shared by the editor-feature unit tests.
//!
//! Every feature test opens the same way: parse a snippet, fail loudly on any
//! syntax error, then ask one editor question about a cursor position. Each
//! `mod tests` used to carry its own copy of that preamble, so the copies
//! drifted apart on their failure messages while asserting the same thing.

use osprey_ast::Program;

/// The feature tests' shared document: one fully annotated function and one
/// call. `satAdd` is total ([ARITH-EFFECT-TOTAL-HELPERS]), so the file-scope
/// call needs no `Arith` policy and the program type-checks with exactly two
/// redundant-annotation warnings, on its parameters: `satAdd` works at every
/// integer size, so the return annotation is what keeps `add` at `int`.
pub(crate) const ADD_SRC: &str =
    "fn add(a: int, b: int) -> int = satAdd(a, b)\nlet total = add(1, 2)\n";

/// Parse `src`, asserting it is syntactically valid. A snippet the PARSER
/// rejects must never be scored as a passing editor view.
pub(crate) fn parsed(src: &str) -> Program {
    let parsed = osprey_syntax::parse_program(src);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    parsed.program
}

/// The symbol view of a valid snippet — the rendering the inference-view tests
/// inspect.
pub(crate) fn symbols(src: &str) -> String {
    crate::analysis::symbols_json(&parsed(src))
}

/// Whether `s` mentions an inference name (`t5`, `t42`): a `t` that starts an
/// identifier and is followed by a digit. Anchoring on the identifier boundary
/// keeps `int5` or a field named `total2` from matching while catching every
/// position a type is rendered into — `<t5>`, `(t5)`, `-> t5`, ` t5,`. Pinned
/// by the positive/negative leak-detector case in `inferred_views`.
pub(crate) fn mentions_inference_name(s: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    s.match_indices('t').any(|(at, _)| {
        let before = s.get(..at).expect("char boundary").chars().next_back();
        let starts_identifier = before.is_none_or(|c| !is_ident(c));
        let then_digit = s
            .get(at + 1..)
            .expect("char boundary")
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit());
        starts_identifier && then_digit
    })
}

/// The 0-based column just inside the first occurrence of `needle` on 0-based
/// `line` of `src` — a cursor position over that word.
pub(crate) fn col_of(src: &str, line: usize, needle: &str) -> u32 {
    let text = src.lines().nth(line).expect("line exists");
    let at = text.find(needle).expect("needle on line");
    u32::try_from(at).expect("column fits") + 1
}

/// An isolated project removed even when a regression assertion fails.
pub(crate) struct ProjectFixture {
    pub(crate) root: std::path::PathBuf,
    extension: String,
}

impl ProjectFixture {
    pub(crate) fn new(extension: &str) -> std::io::Result<Self> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "osprey-live-{}-{:?}-{extension}-{id}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(root.join("src"))?;
        std::fs::write(
            root.join("osprey.toml"),
            format!(
                "[project]\nsource_roots = [\"src\"]\ndefault_namespace = \"live\"\nentry = \"src/main.{extension}\"\n"
            ),
        )?;
        Ok(Self {
            root,
            extension: extension.to_string(),
        })
    }

    pub(crate) fn write(&self, name: &str, source: &str) -> std::io::Result<String> {
        let path = self.root.join(format!("src/{name}.{}", self.extension));
        std::fs::write(&path, source)?;
        lspkit_server::uri::path_to_uri(&path).map_err(std::io::Error::other)
    }
}

impl Drop for ProjectFixture {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.root));
    }
}

/// The `file://` URI of a repository file `relative` to this crate, with `..`
/// folded away, spelled as the platform's editor would send it.
pub(crate) fn repo_uri(relative: &str) -> String {
    let mut path = std::path::PathBuf::new();
    for part in std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(relative)
        .components()
    {
        match part {
            std::path::Component::ParentDir => {
                let _parent = path.pop();
            }
            std::path::Component::CurDir => {}
            other => path.push(other),
        }
    }
    lspkit_server::uri::path_to_uri(&path).expect("a repository path is absolute")
}

pub(crate) fn view(uri: &str) -> crate::workspace::View {
    let vfs = lspkit::vfs::Vfs::new(lspkit::vfs::PositionEncoding::Utf16);
    crate::project_cache::ProjectCache::default().typed_view(uri, &vfs)
}

macro_rules! disk_feature {
    ($module:ident::$name:ident -> $result:ty $(, $extra:ident: $ty:ty)?) => {
        pub(crate) fn $name(text: &str, uri: &str, line: u32, character: u32, encoding: lspkit::vfs::PositionEncoding $(, $extra: $ty)?) -> $result {
            crate::$module::$name(text, uri, line, character, encoding $(, $extra)?, &view(uri))
        }
    };
}

disk_feature!(features::definition -> Vec<crate::model::Location>);
pub(crate) fn references(
    text: &str,
    uri: &str,
    line: u32,
    character: u32,
    encoding: lspkit::vfs::PositionEncoding,
    include_declaration: bool,
) -> Vec<crate::model::Location> {
    let vfs = lspkit::vfs::Vfs::new(lspkit::vfs::PositionEncoding::Utf16);
    let project = crate::project_cache::ProjectCache::default().users_view(uri, &vfs);
    crate::features::references(
        text,
        uri,
        line,
        character,
        encoding,
        include_declaration,
        &project,
    )
}
disk_feature!(features::signature_help -> Option<crate::model::SignatureInfo>);
disk_feature!(hover::hover -> Option<String>);
disk_feature!(complete::completion -> Vec<crate::model::CompletionItem>);
disk_feature!(effects::implementations -> Vec<crate::model::Location>);
