use super::{
    executable_folders, fresh_runtime, needs_libm, platform_flags, runtime_archive,
    runtime_lib_candidates, windows_platform_flags, WINDOWS_MAIN_STACK, WINDOWS_NO_TIMESTAMP,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[test]
fn an_archive_older_than_its_runtime_sources_is_refused_with_the_rebuild() {
    // A stale archive lacks the objects newer sources added, and the host
    // linker would report their symbols undefined instead.
    let root = std::env::temp_dir().join(format!("osprey-stale-rt-{}", std::process::id()));
    let (bin, runtime) = (
        root.join("src/toolchain/compiler/bin"),
        root.join("src/toolchain/compiler/runtime"),
    );
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::create_dir_all(&runtime).expect("runtime");
    let archive = bin.join("libosprey_runtime_macos.a");
    let source = runtime.join("json_codec.c");
    std::fs::write(&archive, super::own_stamp()).expect("archive");
    std::fs::write(&source, b"int json;\n").expect("source");
    let stamp = |path: &Path, age: u64| {
        let file = std::fs::File::options()
            .write(true)
            .open(path)
            .expect("open");
        file.set_modified(SystemTime::now() - Duration::from_secs(age))
            .expect("mtime");
    };
    stamp(&archive, 600);
    stamp(&source, 60);
    let stale = fresh_runtime(&archive.display().to_string());
    stamp(&source, 1200);
    let fresh = fresh_runtime(&archive.display().to_string());
    let inputs = archive.with_extension("a.inputs");
    std::fs::write(
        &inputs,
        b"1 1 src/toolchain/compiler/runtime/json_codec.c\n",
    )
    .expect("selected runtime source receipt");
    let ignored = runtime.join("gpu_device_tests.c");
    std::fs::write(&ignored, b"int test_only;\n").expect("unlinked test source");
    let unrelated = fresh_runtime(&archive.display().to_string());
    stamp(&source, 60);
    let selected_stale = fresh_runtime(&archive.display().to_string());
    stamp(&source, 1200);
    for unusable in ["", "corrupt source receipt"] {
        std::fs::write(&inputs, unusable).expect("unusable receipt");
        assert!(
            fresh_runtime(&archive.display().to_string()).is_err(),
            "unusable receipts retain conservative freshness checking"
        );
    }
    let installed = root.join("libosprey_runtime_macos.a");
    std::fs::write(&installed, super::own_stamp()).expect("installed archive");
    let shipped = fresh_runtime(&installed.display().to_string());
    std::fs::remove_dir_all(&root).expect("cleanup");
    let message = stale.expect_err("stale archive");
    assert!(
        message.contains("json_codec.c") && message.contains("make _runtime_macos"),
        "{message}"
    );
    assert!(fresh.is_ok() && shipped.is_ok());
    assert!(
        unrelated.is_ok(),
        "unlinked source must not invalidate archive: {unrelated:?}"
    );
    assert!(
        selected_stale.is_err(),
        "selected source must retain freshness gate"
    );
}

#[test]
fn libm_is_linked_for_each_spelling_that_reaches_it_and_nothing_else() {
    // [BUILTIN-MATH] / [FLOAT-IEEE-RESULTS]: every IR spelling whose
    // lowering needs libm, and near misses that must not drag it in.
    for ir in [
        "%r = frem double %a, %b",
        "call double @llvm.exp.f64(double 1.0)",
        "call double @llvm.log.f64(double 1.0)",
        "call double @tanh(double 1.0)",
        "call double @llvm.sin.f64(double 1.0)",
        "call double @llvm.cos.f64(double 1.0)",
        "call double @llvm.log2.f64(double 1.0)",
        "call double @llvm.log10.f64(double 1.0)",
        "call double @llvm.pow.f64(double 1.0, double 2.0)",
        "call double @llvm.copysign.f64(double 1.0, double -1.0)",
        "call double @llvm.floor.f64(double 1.0)",
        "call double @llvm.ceil.f64(double 1.0)",
        "call double @llvm.trunc.f64(double 1.0)",
        "call double @llvm.roundeven.f64(double 1.0)",
        "call double @asin(double 1.0)",
        "call double @acos(double 1.0)",
        "call double @atan(double 1.0)",
        "call double @atan2(double 1.0, double 2.0)",
        "call double @sinh(double 1.0)",
        "call double @cosh(double 1.0)",
        "call double @asinh(double 1.0)",
        "call double @acosh(double 1.0)",
        "call double @atanh(double 1.0)",
        "call double @log1p(double 1.0)",
        "call double @expm1(double 1.0)",
        "call double @tan(double 1.0)",
        "call double @erf(double 1.0)",
        "call double @erfc(double 1.0)",
        "call double @hypot(double 1.0, double 2.0)",
        "call float @tanhf(float 1.0)",
        "call float @llvm.exp.f32(float 1.0)",
        "call float @llvm.log.f32(float 1.0)",
    ] {
        assert!(needs_libm(ir), "{ir}");
    }
    for ir in [
        "",
        "call double @llvm.sqrt.f64(double 1.0)",
        "%r = fadd double %a, %b",
        "call float @llvm.sqrt.f32(float 1.0)",
        "declare double @tanh2(double)",
        "call double @sinf(float 1.0)",
        "call double @powf(float 1.0, float 2.0)",
    ] {
        assert!(!needs_libm(ir), "{ir}");
    }
}

#[test]
fn windows_http_links_winsock_and_crypt32() {
    let plain = windows_platform_flags(false);
    assert!(plain.contains(&WINDOWS_MAIN_STACK.to_owned()));
    assert!(plain.contains(&WINDOWS_NO_TIMESTAMP.to_owned()));
    assert!(plain.contains(&"-lpthread".to_owned()));
    assert!(!plain.contains(&"-lws2_32".to_owned()));
    assert!(!plain.contains(&"-lcrypt32".to_owned()));

    let http = windows_platform_flags(true);
    assert!(http.contains(&"-lws2_32".to_owned()));
    assert!(http.contains(&"-lcrypt32".to_owned()));
}

#[test]
fn native_unix_platform_flags_strip_dead_code() {
    let flags = platform_flags(false, false);
    if cfg!(target_os = "macos") {
        assert!(flags.contains(&"-Wl,-dead_strip".to_owned()), "{flags:?}");
    } else if cfg!(target_os = "linux") {
        assert!(flags.contains(&"-Wl,--gc-sections".to_owned()), "{flags:?}");
    }
}

#[test]
fn a_homebrew_prefix_lib_beside_bin_is_searched() {
    let resolves = |name: &str, bin: &str, expected: &str| {
        let candidates = runtime_lib_candidates(name, &[PathBuf::from(bin)]);
        assert!(
            candidates
                .iter()
                .any(|candidate| Path::new(candidate) == Path::new(expected)),
            "{candidates:#?}"
        );
    };
    resolves(
        "libfiber_runtime_gc.a",
        "/opt/homebrew/Cellar/osprey/0.22.0/bin",
        "/opt/homebrew/Cellar/osprey/0.22.0/lib/libfiber_runtime_gc.a",
    );
    resolves(
        "libosprey_runtime_macos.a",
        "/opt/homebrew/bin",
        "/opt/homebrew/lib/libosprey_runtime_macos.a",
    );
}

/// [FFI-LINK-OWN-RUNTIME]: a compiler started through a link looks beside the
/// real file first, then beside the link.
#[cfg(unix)]
#[test]
fn a_linked_compiler_looks_where_the_file_is_and_then_where_the_link_is() {
    let root = std::env::temp_dir().join(format!("osprey-linked-{}", std::process::id()));
    let root = osprey_project::paths::canonical_or_given(&root);
    let (real, links) = (root.join("cellar/bin"), root.join("links"));
    for folder in [&real, &links] {
        std::fs::create_dir_all(folder).expect("folder");
    }
    std::fs::write(real.join("osprey"), "").expect("compiler");
    std::os::unix::fs::symlink(real.join("osprey"), links.join("osprey")).expect("link");
    let real = osprey_project::paths::canonical(&real).expect("folder");
    let linked = executable_folders(links.join("osprey"));
    let direct = executable_folders(real.join("osprey"));
    let gone = executable_folders(root.join("gone/osprey"));
    std::fs::remove_dir_all(&root).expect("cleanup");
    assert_eq!(linked, [real.clone(), links.clone()]);
    assert_eq!(direct, vec![real.clone()]);
    assert_eq!(gone, [root.join("gone")]);
    let candidates = runtime_lib_candidates("x.a", &linked);
    let place = |folder: &Path| {
        let archive = folder.join("x.a").display().to_string();
        candidates
            .iter()
            .position(|candidate| *candidate == archive)
    };
    assert_eq!(place(&real), Some(0), "{candidates:#?}");
    assert!(place(&links) > place(&real), "{candidates:#?}");
}

#[test]
fn a_runtime_that_is_nowhere_is_named_with_how_to_get_it() {
    for (http, name) in [
        (false, "libfiber_runtime_absent.a"),
        (true, "libhttp_runtime_absent.a"),
    ] {
        let expected = format!(
            "{name} not found beside this compiler; reinstall Osprey, or run `make _runtime` in a checkout"
        );
        assert_eq!(runtime_archive(http, "absent"), Err(expected));
    }
}
