//! [IOS-HOST-ABI] [ANDROID-HOST-ABI] What a library publishes to its host.
use super::target_capabilities::{compile_as, succeeded, RESTRICTED_TARGETS};

/// The functions that `ir` publishes, without those every library has.
fn exports(ir: &str) -> Vec<&str> {
    ir.lines()
        .filter(|line| line.starts_with("define "))
        .filter_map(|line| line.split_once(" @osprey_")?.1.split_once('('))
        .map(|(name, _)| name)
        .filter(|name| !["host_abi_version", "release_string", "main"].contains(name))
        .collect()
}

/// Each file, its text and what it publishes.
const LIBRARIES: [(&str, &str, &[&str]); 3] = [
    (
        "scale.clj",
        "(defn scale [n] (* n 3))\n(println (scale 2))\n",
        &[],
    ),
    (
        "scale.dart",
        "int scale(int n) => n * 3;\nvoid main() { print(scale(2)); }\n",
        &["scale"],
    ),
    (
        "scale.osp",
        "fn scale(n: int) -> int = wrapMul(n, 3)\nprint(scale(2))\n",
        &["scale"],
    ),
];

/// A library publishes what its entry file declares. The runtime that a Clojure
/// or Dart file is bundled with is declared in the compiler's own source.
#[test]
fn bundled_runtime_functions_never_cross_the_boundary() -> std::io::Result<()> {
    for target in RESTRICTED_TARGETS.iter().filter(|name| **name != "wasm32") {
        for (file, source, own) in LIBRARIES {
            let ir = succeeded(&compile_as(file, source, target)?);
            let exports = exports(&ir);
            let agree = |(export, own): (&&str, &&str)| export.ends_with(own);
            assert!(
                exports.len() == own.len() && exports.iter().zip(own).all(agree),
                "{file} on {target}: {exports:?}"
            );
            assert!(ir.contains(" @osprey_main("), "{file} on {target}");
        }
    }
    Ok(())
}
