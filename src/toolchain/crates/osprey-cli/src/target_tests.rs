//! The table answers what three enums and a match on names used to [TARGET-MODEL-TABLE].

use super::*;

const NAMES: [&str; 11] = [
    "native",
    "wasm32",
    "ios",
    "ios-sim",
    "macos",
    "android-arm64",
    "android-x64",
    "linux-x64",
    "linux-arm64",
    "windows-x64",
    "python",
];

#[test]
fn usage_and_the_unknown_target_error_list_every_row_in_table_order() {
    assert_eq!(names("|"), NAMES.join("|"));
    assert_eq!(usage_flag(), format!("[--target={}]", NAMES.join("|")));
    assert_eq!(
        unknown("riscv"),
        format!("unknown target 'riscv' (available: {})", NAMES.join(", "))
    );
    let usage = crate::invocation::USAGE.to_string();
    assert_eq!(usage.matches(&usage_flag()).count(), 2, "{usage}");
    assert!(!usage.contains("{target}"), "{usage}");
}

#[test]
fn every_name_selects_its_own_row_and_nothing_else_does() {
    for name in NAMES {
        assert_eq!(find(name).map(|target| target.name.as_str()), Some(name));
    }
    for other in ["", "linux", "windows", "Native", "wasm", "ios_sim"] {
        assert_eq!(find(other), None, "{other}");
    }
    assert_eq!(default().name, "native");
    assert_eq!(all().len(), NAMES.len());
}

#[test]
fn artifacts_decide_extensions_and_default_memory() {
    let python = if cfg!(target_os = "macos") { ".dylib" } else { ".so" };
    for (name, extension, memory) in [
        ("native", "", "gc"),
        ("wasm32", ".wasm", "arc"),
        ("ios", ".a", "arc"),
        ("android-x64", ".a", "arc"),
        ("windows-x64", ".a", "arc"),
        ("python", python, "arc"),
    ] {
        assert_eq!(row(name).extension(), extension, "{name}");
        assert_eq!(row(name).default_memory(), memory, "{name}");
    }
    for name in NAMES {
        let archive = row(name).is_host_archive();
        assert_eq!(archive, row(name).extension() == ".a", "{name}");
        assert_eq!(row(name).emitter, Emitter::Llvm, "{name}");
    }
    assert!(row("native").is_executable() && !row("wasm32").is_executable());
    assert!(row("wasm32").is_wasm_module() && row("python").is_python_library());
}

#[test]
fn platforms_state_triples_runtimes_and_the_bool_abi() {
    for (name, triple, runtime, extends) in [
        ("ios", "arm64-apple-ios15.0", "libosprey_runtime_ios_arc.a", false),
        (
            "ios-sim",
            "arm64-apple-ios15.0-simulator",
            "libosprey_runtime_ios_sim_arc.a",
            false,
        ),
        ("macos", "arm64-apple-macos12.0", "libosprey_runtime_macos_arc.a", false),
        (
            "android-arm64",
            "aarch64-linux-android26",
            "libosprey_runtime_android_arm64_arc.a",
            false,
        ),
        (
            "android-x64",
            "x86_64-linux-android26",
            "libosprey_runtime_android_x64_arc.a",
            true,
        ),
        ("linux-x64", "", "libfiber_runtime_arc.a", true),
        ("linux-arm64", "", "libfiber_runtime_arc.a", false),
        ("windows-x64", "", "libfiber_runtime_arc.a", true),
        ("wasm32", "wasm32-wasip1", "libosprey_runtime_wasm_arc.a", false),
    ] {
        let target = row(name);
        assert_eq!(target.platform.triple, triple, "{name}");
        assert_eq!(target.runtime_archive("arc"), runtime, "{name}");
        assert_eq!(target.zero_extends_bool(), extends, "{name}");
    }
    assert_eq!(row("wasm32").platform.pointer_bits, 32);
    assert_eq!(row("native").platform.pointer_bits, 64);
}

#[test]
fn capabilities_are_stated_per_row() {
    use capability::{FIBERS, HTTP, LINK_DIRECTIVES, ONE_SHOT_CONTINUATIONS, TERMINAL};
    for (name, has, lacks) in [
        ("native", [FIBERS, HTTP, ONE_SHOT_CONTINUATIONS], [""; 2]),
        ("wasm32", [FIBERS, LINK_DIRECTIVES, FIBERS], [HTTP, TERMINAL]),
        ("ios", [FIBERS, TERMINAL, FIBERS], [HTTP, LINK_DIRECTIVES]),
        ("python", [TERMINAL, LINK_DIRECTIVES, TERMINAL], [FIBERS, HTTP]),
    ] {
        for capability in has {
            assert!(row(name).has(capability), "{name} has {capability}");
        }
        for capability in lacks {
            assert!(!row(name).has(capability), "{name} lacks {capability}");
        }
    }
}
