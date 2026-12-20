//! The example programs the effect tests run, from this repository's in-repo canaries
//! [EXAMPLES-CANARY-IN-REPO].

use std::path::Path;

/// The text of `relative` under `src/osprey/examples`. The error names the path.
pub(crate) fn example(relative: &str) -> Result<String, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../osprey/examples")
        .join(relative);
    std::fs::read_to_string(&path).map_err(|error| format!("read {}: {error}", path.display()))
}
