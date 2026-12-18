//! The example programs the effect tests run, from osprey-examples' `main` [EXAMPLES-CANARY].

use std::path::Path;

/// The text of `relative` under osprey-examples' `src/osprey/examples`, cloned into
/// `target/downstream/osprey-examples` by `make _checkout_examples`. The error
/// names the path, so a missing checkout fails the test with its remedy.
pub(crate) fn example(relative: &str) -> Result<String, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../target/downstream/osprey-examples/src/osprey/examples")
        .join(relative);
    std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "read {} (clone it with `make _checkout_examples`): {error}",
            path.display()
        )
    })
}
