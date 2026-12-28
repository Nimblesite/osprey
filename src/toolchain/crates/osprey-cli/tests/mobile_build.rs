//! Exercise mobile and desktop driver orchestration without requiring SDKs in Rust CI.
//! Actual object formats and execution are covered by test-ios/test-android.sh and the GPUI
//! host's CI jobs.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "mobile_build/apple_debug.rs"]
mod apple_debug;
#[path = "common/installed.rs"]
mod installed;

const TOOL: &str = r#"#!/bin/sh
set -eu
name=${0##*/}
printf '%s\n' "$@" >> "$MOBILE_TOOL_LOG"
if [ "$name" = xcrun ]; then
    shift 2
    name=$1
    shift
    if [ "$name" = --show-sdk-path ]; then
        printf '%s\n' "$MOBILE_SDK"
        exit 0
    fi
fi
if [ "$name" = "${MOBILE_FAIL_TOOL:-}" ]; then exit 17; fi
if [ "$name" = llvm-ar ]; then
    printf 'mobile archive\n' > "$2"
else
    while [ "$#" -gt 0 ]; do
        case "$1" in
            *.ll) cp "$1" "$MOBILE_IR" ;;
            -o) shift; printf 'mobile archive\n' > "$1" ;;
        esac
        shift
    done
fi
"#;

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> std::io::Result<Self> {
        let root =
            std::env::temp_dir().join(format!("osprey_mobile_build_{name}_{}", std::process::id()));
        fs::create_dir_all(root.join("src/toolchain/compiler/bin"))?;
        fs::create_dir_all(root.join("sdk"))?;
        for runtime in ["ios", "ios_sim", "macos", "android_arm64", "android_x64"] {
            fs::write(
                root.join(format!(
                    "src/toolchain/compiler/bin/libosprey_runtime_{runtime}_arc.a"
                )),
                installed::runtime_of(installed::own_version()),
            )?;
        }
        fs::write(root.join("app.osp"), "fn answer() = 42\n")?;
        let fixture = Self(root);
        installed::install(&fixture.compiler())?;
        Self::tool(&fixture.0.join("xcrun"))?;
        for version in ["9.9", "28.2"] {
            for tool in ["clang", "llvm-ar"] {
                Self::tool(&fixture.ndk_bin(version).join(tool))?;
            }
        }
        Ok(fixture)
    }

    /// The compiler, installed in the fixture: it links the runtime found from where it is.
    fn compiler(&self) -> PathBuf {
        self.0.join("osprey")
    }

    fn ndk_bin(&self, version: &str) -> PathBuf {
        let host = if cfg!(target_os = "macos") {
            "darwin-x86_64"
        } else {
            "linux-x86_64"
        };
        self.0.join(format!(
            "sdk/ndk/{version}/toolchains/llvm/prebuilt/{host}/bin"
        ))
    }

    fn tool(path: &Path) -> std::io::Result<()> {
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| std::io::Error::other("tool parent"))?,
        )?;
        fs::write(path, TOOL)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
    }

    fn command(&self, target: &str, output: &str) -> Command {
        let mut cmd = Command::new(self.compiler());
        let _ = cmd
            .current_dir(&self.0)
            .args(["app.osp", "--compile", "-o", output])
            .arg(format!("--target={target}"))
            .env("OSPREY_XCRUN", self.0.join("xcrun"))
            .env("ANDROID_HOME", self.0.join("sdk"))
            .env_remove("ANDROID_NDK_HOME")
            .env_remove("ANDROID_NDK_ROOT")
            .env_remove("MOBILE_FAIL_TOOL")
            .env("MOBILE_SDK", self.0.join("sdk"))
            .env("MOBILE_TOOL_LOG", self.0.join("tools.log"))
            .env("MOBILE_IR", self.0.join("emitted.ll"));
        cmd
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn fails(output: &Output, diagnostic: &str) {
    assert!(!output.status.success(), "unexpected success: {output:?}");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains(diagnostic), "{error}");
}

/// A finished slice build's published artifacts: it succeeded, the archive
/// carries its bytes, the header publishes the C ABI and the IR was emitted.
/// The tool log is handed back for the caller's target-specific checks.
fn published_artifacts(fixture: &Fixture, result: &Output) -> std::io::Result<String> {
    assert!(result.status.success(), "{result:?}");
    assert_eq!(
        fs::read_to_string(fixture.0.join("output/app.a"))?,
        "mobile archive\n"
    );
    let header = fs::read_to_string(fixture.0.join("output/app.h"))?;
    assert!(header.contains("int64_t osprey_answer(void)"), "{header}");
    let ir = fs::read_to_string(fixture.0.join("emitted.ll"))?;
    assert!(ir.contains("define i64 @osprey_answer()"), "{ir}");
    fs::read_to_string(fixture.0.join("tools.log"))
}

#[test]
fn mobile_builds_publish_matching_headers_archives_and_clean_scratch() -> std::io::Result<()> {
    for (target, triple, runtime) in [
        ("ios", "arm64-apple-ios15.0", "ios"),
        ("ios-sim", "arm64-apple-ios15.0-simulator", "ios_sim"),
        ("macos", "arm64-apple-macos12.0", "macos"),
        ("android-arm64", "aarch64-linux-android26", "android_arm64"),
        ("android-x64", "x86_64-linux-android26", "android_x64"),
    ] {
        let fixture = Fixture::new(target)?;
        let result = fixture.command(target, "output/app.a").output()?;
        let log = published_artifacts(&fixture, &result)?;
        assert!(
            log.lines().any(|line| line == format!("--target={triple}")),
            "{log}"
        );
        assert!(
            log.contains(&format!("libosprey_runtime_{runtime}_arc.a")),
            "{log}"
        );
        let scratch_ir = log
            .lines()
            .find(|line| line.ends_with("/app.ll"))
            .expect("IR argument");
        assert!(!Path::new(scratch_ir).exists(), "scratch leaked: {log}");
    }
    Ok(())
}

#[test]
fn mobile_tool_failure_does_not_replace_existing_artifacts() -> std::io::Result<()> {
    for (target, archiver) in [("ios-sim", "libtool"), ("android-arm64", "llvm-ar")] {
        let fixture = Fixture::new(&format!("failure-{target}"))?;
        fs::write(fixture.0.join("app.a"), "previous archive")?;
        fs::write(fixture.0.join("app.h"), "previous header")?;
        for tool in ["clang", archiver] {
            fails(
                &fixture
                    .command(target, "app.a")
                    .env("MOBILE_FAIL_TOOL", tool)
                    .output()?,
                "failed",
            );
            assert_eq!(
                fs::read_to_string(fixture.0.join("app.a"))?,
                "previous archive"
            );
            assert_eq!(
                fs::read_to_string(fixture.0.join("app.h"))?,
                "previous header"
            );
        }
        fails(
            &fixture.command(target, "app.o").output()?,
            "must end in .a",
        );
    }
    Ok(())
}

/// The desktop slice of the system running the test, if it has one; a Mac builds `macos`.
fn host_desktop_target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux-x64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        _ => None,
    }
}

/// The fixture with a native runtime archive for every memory backend.
fn desktop_fixture(name: &str) -> std::io::Result<Fixture> {
    let fixture = Fixture::new(name)?;
    for memory in ["", "_gc", "_arc"] {
        let runtime = format!("src/toolchain/compiler/bin/libfiber_runtime{memory}.a");
        fs::write(
            fixture.0.join(runtime),
            installed::runtime_of(installed::own_version()),
        )?;
    }
    Ok(fixture)
}

/// A desktop build with the stub tools as the host's `OSPREY_CC` and `OSPREY_AR`.
fn desktop(fixture: &Fixture, target: &str, output: &str) -> Command {
    let mut cmd = fixture.command(target, output);
    let _ = cmd
        .env("OSPREY_CC", fixture.ndk_bin("28.2").join("clang"))
        .env("OSPREY_AR", fixture.ndk_bin("28.2").join("llvm-ar"));
    cmd
}

/// Another system's slice is refused before any tool runs; a slice is never run, and its output
/// must be an archive. [GPUI-HOST-TARGETS]
#[test]
fn desktop_slices_refuse_other_systems_runs_and_non_archives() -> std::io::Result<()> {
    let fixture = desktop_fixture("desktop-refusals")?;
    let refused = desktop(&fixture, "windows-x64", "app.dll").output()?;
    fails(&refused, "--target=windows-x64 builds on Windows x86_64");
    assert!(
        !fixture.0.join("tools.log").exists(),
        "a refused slice ran a tool"
    );
    let Some(target) = host_desktop_target() else {
        return Ok(());
    };
    fails(
        &desktop(&fixture, target, "app.o").output()?,
        "must end in .a",
    );
    let run = Command::new(fixture.compiler())
        .current_dir(&fixture.0)
        .args(["app.osp", "--run"])
        .arg(format!("--target={target}"))
        .output()?;
    fails(
        &run,
        "use --compile and call it from an Osprey Native desktop host (https://ospreynative.dev/)",
    );
    Ok(())
}

/// This system's slice compiles position-independent code with `OSPREY_CC`, archives it with the
/// native runtime through `OSPREY_AR`, and publishes its header. [GPUI-HOST-TARGETS]
#[test]
fn desktop_slices_build_with_the_hosts_tools() -> std::io::Result<()> {
    let Some(target) = host_desktop_target() else {
        return Ok(());
    };
    let fixture = desktop_fixture("desktop-build")?;
    let result = desktop(&fixture, target, "output/app.a").output()?;
    let log = published_artifacts(&fixture, &result)?;
    assert!(log.lines().any(|line| line == "-fPIC"), "{log}");
    assert!(
        log.contains("src/toolchain/compiler/bin/libfiber_runtime"),
        "{log}"
    );
    Ok(())
}

#[test]
fn mobile_sdk_errors_are_actionable_and_ndk_overrides_win() -> std::io::Result<()> {
    let fixture = Fixture::new("discovery")?;
    // Each target with its toolchain variable pointed at a missing path names
    // what to install.
    for (target, key, message) in [
        ("ios", "OSPREY_XCRUN", "install Xcode"),
        ("ios-sim", "MOBILE_SDK", "iphonesimulator SDK unavailable"),
        ("macos", "MOBILE_SDK", "macosx SDK unavailable"),
        (
            "android-arm64",
            "ANDROID_NDK_HOME",
            "Android NDK clang not found",
        ),
        (
            "android-arm64",
            "ANDROID_NDK_ROOT",
            "Android NDK clang not found",
        ),
    ] {
        let missing = fixture.0.join("missing");
        fails(
            &fixture
                .command(target, "app.a")
                .env(key, missing)
                .output()?,
            message,
        );
    }
    // The numeric newest version wins (28.2 > 9.9), even when 9.9 has a broken compiler.
    fs::remove_file(fixture.ndk_bin("9.9").join("clang"))?;
    let result = fixture.command("android-arm64", "app.a").output()?;
    assert!(result.status.success(), "{result:?}");
    fails(
        &fixture
            .command("android-arm64", "app.a")
            .env("ANDROID_HOME", fixture.0.join("missing"))
            .output()?,
        "Android NDK not found",
    );
    Ok(())
}

/// An Android slice with no NDK anywhere it looks (no NDK or SDK variable and no SDK under the
/// home directory) names the missing NDK and publishes nothing.
#[test]
fn android_builds_name_a_missing_ndk() -> std::io::Result<()> {
    let fixture = Fixture::new("android-missing")?;
    let mut nowhere = fixture.command("android-arm64", "output/app.a");
    let _ = nowhere
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .env("HOME", fixture.0.join("empty-home"));
    fails(
        &nowhere.output()?,
        "Android NDK not found; install it with Android Studio and set ANDROID_NDK_HOME",
    );
    assert!(
        !fixture.0.join("output/app.a").exists(),
        "a failed slice was published"
    );
    Ok(())
}
