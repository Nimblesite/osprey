//! Clearing a discipline's build folder of checkers nothing runs any more
//! ([TYPES-DISCIPLINE-REGISTRY]).
//!
//! A changed input names a new binary under the same compiler, and the old one
//! is never run again. Another compiler's build is a different matter: the
//! editor's compiler and the command line's check one project side by side,
//! and removing the other's checker made each rebuild it on every run and fail
//! when the two ran at once. Such a build is removed only once it has gone
//! unused for [`UNUSED_LIMIT`]; every run marks the build it uses.

use std::path::Path;
use std::time::{Duration, SystemTime};

/// How long another compiler's build may go unused before it is removed.
const UNUSED_LIMIT: Duration = Duration::from_hours(7 * 24);
/// The digits of each digest in a build's name.
const DIGEST: usize = 16;

/// Mark `keep` used and remove every build of discipline `name` beside it that
/// its own compiler replaced or no compiler has used for [`UNUSED_LIMIT`]. A
/// binary still running (Windows refuses to delete it) is left for next time.
pub(super) fn stale(build_dir: &Path, name: &str, keep: &Path) {
    mark_used(keep);
    let Ok(entries) = std::fs::read_dir(build_dir) else {
        return;
    };
    let compiler = compiler_of(keep, name);
    for path in entries.flatten().map(|entry| entry.path()) {
        let built_by = compiler_of(&path, name);
        if path != keep && built_by.is_some() && (built_by == compiler || unused(&path)) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// The compiler digest in `path`'s name when that is how a build of
/// discipline `name` is named: `name-<16 hex>-<16 hex>` and the executable suffix.
fn compiler_of(path: &Path, name: &str) -> Option<String> {
    let file = path.file_name()?.to_string_lossy().into_owned();
    let digests = file
        .strip_prefix(name)?
        .strip_prefix('-')?
        .strip_suffix(std::env::consts::EXE_SUFFIX)?;
    let (inputs, compiler) = digests.split_once('-')?;
    let digest = |text: &str| text.len() == DIGEST && text.chars().all(|c| c.is_ascii_hexdigit());
    (digest(inputs) && digest(compiler)).then(|| compiler.to_owned())
}

/// Record now as the last time `path` was used. Where the system refuses (a
/// handle that may not change times) the build keeps the time it was made.
fn mark_used(path: &Path) {
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Whether nothing has used `path` for [`UNUSED_LIMIT`].
fn unused(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|used| used.elapsed().ok())
        .is_some_and(|age| age > UNUSED_LIMIT)
}
