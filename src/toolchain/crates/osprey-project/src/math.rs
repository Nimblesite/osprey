//! Math sources ([MATH-CODE-SOURCES], `docs/specs/tooling/MathToCode.md`).
//!
//! A `.lean` file under a source root holds mathematics. `osprey-math`
//! generates its module, which is stored under `.osprey/math/` and is what
//! the project compiles ([MATH-CODE-UNTRACKED]).

use crate::discipline::INSTALL_ROOT;
use crate::{ProjectError, SourceFile};
use osprey_syntax::Flavor;
use std::path::{Component, Path, PathBuf};

/// Where generated modules are stored, relative to the owning project.
const GENERATED: &str = ".osprey/math";

/// Whether `path` is a math source.
pub(crate) fn is_math(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == osprey_math::EXTENSION)
}

/// The text of a source; none for a math source, which is read from its path.
pub(crate) fn read_text(path: &Path) -> Result<String, ProjectError> {
    if is_math(path) {
        return Ok(String::new());
    }
    std::fs::read_to_string(path).map_err(|error| ProjectError::io(path, &error))
}

/// The Osprey ML module that a math source stands for, or its refusal at the
/// `.lean` path. `None` for any other source.
#[must_use]
pub fn math_module(path: &Path, source: &str) -> Option<Result<String, ProjectError>> {
    is_math(path).then(|| {
        osprey_math::generate(path, source).map_err(|refusal| ProjectError {
            message: format!("{:?}: {}", refusal.code, refusal.message),
            path: Some(path.to_path_buf()),
            line: Some(refusal.line),
            column: Some(refusal.column),
        })
    })
}

/// Store and parse `module`, which a math source stands for. Anything wrong
/// inside it is reported at the generated path.
///
/// # Errors
/// The refusal of [MATH-CODE-REFUSALS], or a failure to store the module.
pub(crate) fn parse(
    path: &Path,
    module: Result<String, ProjectError>,
) -> Result<SourceFile, Vec<ProjectError>> {
    let text = module.map_err(|refusal| vec![refusal])?;
    let generated = generated_path(path);
    store(&generated, &text).map_err(|error| vec![ProjectError::io(&generated, &error)])?;
    crate::parse_text(generated, text, Some(Flavor::Ml))
}

/// The project that stores a source's generated module: for a source inside
/// an installed package, the app the package is installed in, because a
/// verified release is never written to; else the nearest directory above it
/// that holds a manifest; else the source's own directory.
fn owner(path: &Path) -> PathBuf {
    if let Some((app, _)) = split_around(path, INSTALL_ROOT) {
        return app;
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    parent
        .ancestors()
        .find(|directory| directory.join("osprey.toml").is_file())
        .unwrap_or(parent)
        .to_path_buf()
}

/// `<project>/.osprey/math/<source path>.ospml`.
fn generated_path(path: &Path) -> PathBuf {
    let owner = owner(path);
    let relative = path.strip_prefix(&owner).unwrap_or(path);
    let mut name = owner.join(GENERATED).join(relative).into_os_string();
    name.push(".ospml");
    PathBuf::from(name)
}

/// Write `text` only when it differs from what is stored, and keep the
/// generated tree out of version control by default.
fn store(generated: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(generated).is_ok_and(|stored| stored == text) {
        return Ok(());
    }
    generated.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    let ignore = generated
        .ancestors()
        .find(|directory| directory.ends_with(GENERATED))
        .map(|directory| directory.join(".gitignore"));
    if let Some(ignore) = ignore.filter(|ignore| !ignore.exists()) {
        std::fs::write(ignore, "*\n")?;
    }
    std::fs::write(generated, text)
}

/// The folder a source counts as living in for layout advice: a generated
/// module lives beside the `.lean` source it came from, not in the store.
pub(crate) fn folder(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    Some(
        split_around(parent, GENERATED)
            .map_or_else(|| parent.to_path_buf(), |(owner, rest)| owner.join(rest)),
    )
}

/// What comes before and after the outermost `marker` folder in `path`.
fn split_around(path: &Path, marker: &str) -> Option<(PathBuf, PathBuf)> {
    let parts: Vec<Component<'_>> = path.components().collect();
    let marker: Vec<Component<'_>> = Path::new(marker).components().collect();
    let at = parts
        .windows(marker.len())
        .position(|window| window == marker.as_slice())?;
    Some((
        parts.iter().take(at).collect(),
        parts.iter().skip(at + marker.len()).collect(),
    ))
}
