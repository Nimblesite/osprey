//! Apple driver contracts, independent of SDK availability.

use super::*;
use crate::ios_abi::ExportScope;
use crate::target::row;

#[test]
fn slices_choose_distinct_sdk_triple_and_runtime() {
    assert_eq!(sdk_name(row("ios")), "iphoneos");
    assert_eq!(sdk_name(row("ios-sim")), "iphonesimulator");
    assert_eq!(sdk_name(row("macos")), "macosx");
    assert_eq!(row("macos").platform.triple, "arm64-apple-macos12.0");
    for target in targets() {
        let args = compile_args(
            Path::new("p.ll"),
            Path::new("p.o"),
            Path::new("/sdk path"),
            target,
            &["-O2".to_string()],
        );
        assert!(args.contains(&format!("--target={}", target.platform.triple)));
        assert!(args.contains(&"/sdk path".to_string()));
        assert!(args.contains(&"-c".to_string()));
    }
    let runtimes: std::collections::BTreeSet<_> =
        targets().iter().map(|t| t.runtime_archive("arc")).collect();
    assert_eq!(
        runtimes.len(),
        targets().len(),
        "every slice links its own runtime"
    );
}

fn targets() -> [&'static Target; 3] {
    [row("ios"), row("ios-sim"), row("macos")]
}

#[test]
fn archive_contains_program_and_matching_runtime_without_an_executable_entry() {
    let args = archive_args(Path::new("app.o"), "runtime.a", Path::new("out.a"));
    assert_eq!(
        args,
        ["libtool", "-static", "-o", "out.a", "app.o", "runtime.a"]
    );
    assert!(validate_output(Path::new("out.a"), row("macos")).is_ok());
    let error = validate_output(Path::new("out.h"), row("macos")).expect_err("header output");
    assert!(error.starts_with("macOS output"), "{error}");
}

#[test]
fn rejects_unsupported_build_options_before_toolchain_work() {
    for option in ["--memory=gc", "--profile", "--run"] {
        for target in targets() {
            let args =
                ["app.osp", &format!("--target={}", target.name), option].map(str::to_string);
            let rejected = match crate::parse_args(&args) {
                Ok(cli) => validate(&cli, target).is_err(),
                Err(message) => {
                    cfg!(windows) && option == "--profile" && message.contains("--profile")
                }
            };
            assert!(rejected, "{option} {}", target.name);
        }
    }
    // [IOS-TARGET-DEBUG] A debugger flag is honoured, not refused.
    for option in ["--memory=arc", "--debug", "--debug-info=none"] {
        for target in targets() {
            let name = format!("--target={}", target.name);
            let args = ["app.osp", &name, "--compile", option].map(str::to_string);
            let cli = crate::parse_args(&args).expect("valid arguments");
            assert!(validate(&cli, target).is_ok(), "{option} {}", target.name);
        }
    }
}

#[test]
fn scratch_paths_are_unique_and_cleaned_on_failure() {
    let first = Scratch::new("app.osp", sdk_name(row("ios"))).expect("temp directory");
    let second = Scratch::new("app.osp", sdk_name(row("ios"))).expect("temp directory");
    let path = first.path.clone();
    assert_ne!(path, second.path);
    assert!(path.is_dir());
    drop(first);
    assert!(!path.exists());
}

#[test]
fn publishes_archive_and_header_in_new_output_directory() {
    let scratch = Scratch::new("publish.osp", sdk_name(row("ios"))).expect("scratch");
    let archive = scratch.path.join("source.a");
    write(&archive, "archive").expect("fixture");
    let out = scratch.path.join("new/app.a");
    publish(&archive, &out, "header").expect("published");
    assert_eq!(std::fs::read_to_string(&out).expect("archive"), "archive");
    assert_eq!(
        std::fs::read_to_string(out.with_extension("h")).expect("header"),
        "header"
    );
}

#[test]
fn app_globals_remain_initialized_after_the_host_calls_entry() {
    // [IOS-TARGET-ENTRY] An app library outlives its initialization call.
    let parsed = osprey_syntax::parse_program(
        "let greeting = \"hello\" + \" world\"\nfn greet() = greeting\n",
    );
    assert_eq!(
        osprey_types::check_program(&parsed.program),
        Vec::<osprey_types::TypeError>::new()
    );
    let (ir, header) = source(
        &parsed.program,
        "globals.osp",
        row("ios"),
        &ExportScope::EntrySource(None),
        None,
    )
    .expect("library source");
    crate::testkit::shows(&header, &["osprey_greet(void)"]);
    crate::testkit::contents(
        &ir,
        &["define i32 @osprey_main()"],
        &["store i8* null, i8** @"],
    );
    let executable = osprey_codegen::compile_program(&parsed.program).expect("native source");
    crate::testkit::shows(&executable, &["store i8* null, i8** @"]);
}

#[test]
fn each_slice_names_itself_in_its_header_and_diagnostics() {
    // A simulator build used to emit a header saying `--target=ios` and to
    // report ABI errors against `ios`. Following that instruction rebuilds the
    // DEVICE archive, which cannot link into a simulator host — the generated
    // artifact told the reader to undo the choice they had just made.
    let parsed = osprey_syntax::parse_program("fn greet(name: string) = \"hi ${name}\"\n");
    for (target, name) in targets().map(|target| (target, target.name.as_str())) {
        let (_, header) = source(
            &parsed.program,
            "app.osp",
            target,
            &ExportScope::EntrySource(None),
            None,
        )
        .expect("abi");
        assert!(
            header.contains(&format!("--target={name}")),
            "{name} header must name its own slice:\n{header}"
        );
        crate::testkit::shows(&header, &["[IOS-HOST-ABI]"]);
    }

    // The same slice name must appear in a rejection, so a diagnostic never
    // sends the reader to the other slice.
    let rejected = osprey_syntax::parse_program("extern fn host(values: List<int>) -> int\n");
    for (target, name) in targets().map(|target| (target, target.name.as_str())) {
        let error = source(
            &rejected.program,
            "app.osp",
            target,
            &ExportScope::EntrySource(None),
            None,
        )
        .expect_err("aggregate extern");
        assert!(
            error.contains(&format!("target `{name}`")),
            "{name} diagnostic must name its own slice: {error}"
        );
    }
}

#[test]
fn a_missing_runtime_names_the_make_goal_that_builds_it() {
    assert_eq!(
        targets().map(|target| missing_runtime(target, "arc")),
        [
            "libosprey_runtime_ios_arc.a not found — run `make -C src/toolchain/targets/ios examples` to build the iOS runtime",
            "libosprey_runtime_ios_sim_arc.a not found — run `make -C src/toolchain/targets/ios examples` to build the iOS runtime",
            "libosprey_runtime_macos_arc.a not found — run `make -C src/toolchain/targets/macos examples` to build the macOS runtime",
        ]
    );
}

#[test]
fn mac_and_iphone_slices_share_one_boundary() {
    // [IOS-TARGET-MACOS] One Swift bridge serves every Apple host only if the
    // same program yields the same C declarations and the same adapted IR on
    // each slice; the header may differ in nothing but the slice it names.
    let parsed = osprey_syntax::parse_program(
        "extern fn host_log(message: string, urgent: bool) -> Unit\n\
         fn ready(count: int) = count > 2\n\
         fn label(count: int, scale: float) = \"${count} x ${scale}\"\n",
    );
    let (ios_ir, ios_header) = source(
        &parsed.program,
        "app.osp",
        row("ios"),
        &ExportScope::EntrySource(None),
        None,
    )
    .expect("ios abi");
    let (mac_ir, mac_header) = source(
        &parsed.program,
        "app.osp",
        row("macos"),
        &ExportScope::EntrySource(None),
        None,
    )
    .expect("macos abi");
    assert_eq!(mac_ir, ios_ir);
    assert_eq!(
        mac_header,
        ios_header
            .replace("Osprey ios ", "Osprey macos ")
            .replace("--target=ios", "--target=macos")
    );
    for declaration in [
        "void host_log(const char *message, bool urgent);",
        "bool osprey_ready(int64_t count);",
        "const char *osprey_label(int64_t count, double scale);",
    ] {
        assert!(
            mac_header.contains(declaration),
            "{declaration}\n{mac_header}"
        );
    }
}
