//! Device-form pins: float32 accumulator width, scan and filter order,
//! mapped file regions and binary bytes
//! ([GPU-DEVICE-NATIVE], [GPU-MATMUL]).
use std::path::Path;
use std::process::Command;

use super::{
    assert_stdout, fixture_literal_path, manifest, preferred_backend, program, repo, run_plain,
};

/// [GPU-DEVICE-NATIVE] An open literal seed uses the inferred binary32 slot.
#[test]
fn float32_reductions_round_at_the_inferred_accumulator_width() {
    let source = r#"
fn add(a, b) = a + b
fn main() = {
    handle GpuBackend { fail fault => print("${fault.operation}: ${fault.message}") }
    match toGpu([toFloat32(16777216.0), toFloat32(1.0), toFloat32(-16777216.0)]) {
        Success { value } => {
            let xs = value
            match gpuFold(xs, 0.0, add) {
                Success { value } => print("${value} ${gpuGet(xs, 0) ?: toFloat32(99.0)}")
                Error { message: error } => print(toString(error))
            }
        }
        Error { message: message } => print(message)
    }
}
"#;
    let path = program("reduction32", "osp", source).expect("write reduction fixture");
    assert_device_form(&path, "host", "0.0 16777216.0\n");
    std::fs::remove_file(path).expect("remove reduction fixture");
}
/// [GPU-FOLD] Erased host metadata must retain the device body's numeric width.
/// [GPU-SCAN] [GPU-FILTER] Both sequential shapes preserve binary32 elements.
#[test]
fn typed_scan_and_filter_keep_their_device_form_and_order() {
    let source = r#"
fn add(a, b) = a + b
fn main() = {
    handle GpuBackend { fail fault => print("${fault.operation}: ${fault.message}") }
    match toGpu([toFloat32(1.0), toFloat32(-2.0), toFloat32(3.0)]) {
        Success { value } => {
            let xs = value
            match gpuFilter(xs, fn(x) => x > 0.0) {
                Success { value } => {
                    let positives = value
                    match gpuScan(xs, 0.0, add) {
                        Success { value } => print("${gpuLength(positives)} ${gpuGet(positives, 0) ?: toFloat32(99.0)} ${gpuGet(positives, 1) ?: toFloat32(99.0)} ${gpuGet(value, 2) ?: toFloat32(99.0)}")
                        Error { message: error } => print(toString(error))
                    }
                }
                Error { message: error } => print(toString(error))
            }
        }
        Error { message: message } => print(message)
    }
}
"#;
    let path = program("sequence32", "osp", source).expect("write sequence fixture");
    assert_device_form(&path, &preferred_backend(), "2 1.0 3.0 2.0\n");
    std::fs::remove_file(path).expect("remove sequence fixture");
}
/// The `--llvm` text of a project; empty when it does not compile.
pub(super) fn llvm(path: &Path) -> String {
    Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(repo())
        .arg(path)
        .arg("--llvm")
        .output()
        .map_or_default(|out| String::from_utf8_lossy(&out.stdout).into_owned())
}
/// The temp fixture `path` has a device form and prints `expected` on
/// `backend`: none of the kernels it names is declined.
fn assert_device_form(path: &Path, backend: &str, expected: &str) {
    let ir = llvm(path);
    let named = path.display();
    assert!(!ir.contains(GPU_DECLINED), "{named}: no device form");
    assert_stdout(path, backend, expected);
}
/// The `label`'s finished run: its output, stdout and stderr, once it ran.
fn finished(
    run: std::io::Result<std::process::Output>,
    label: &str,
) -> Result<(std::process::Output, String, String), Box<dyn std::error::Error>> {
    assert!(run.is_ok(), "{label}: not run");
    let output = run?;
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    Ok((output, stdout, stderr))
}
/// [LLM-WEIGHTS-MAPPED] A mapped region is the file's own bytes on the host and
/// on the GPU: `w` at byte 124, its square through the device product, single
/// bytes at `uint8`, and each refusal naming its reason.
#[test]
fn a_mapped_file_region_reads_the_same_on_host_and_device() -> Result<(), Box<dyn std::error::Error>>
{
    let path = fixture_literal_path();
    let osp = "let nine: float32 = toFloat32(9.0)\nlet small: uint8 = 9\n\
fn wide(b: GpuBuffer<float32>) = print(\"${gpuLength(b)} ${gpuGet(b, 0) ?: nine} ${gpuGet(b, 3) ?: nine}\")\n\
fn region(offset: int, count: int) -> Result<GpuBuffer<float32>, string> = gpuMapFile(\"@P@\", offset, count)\n\
fn bytes() -> Result<GpuBuffer<uint8>, string> = gpuMapFile(\"@P@\", 0, 8)\n\
fn refused(read: Result<GpuBuffer<float32>, string>) = match read {\n    Success { value } => wide(value)\n    Error { message: message } => print(message)\n}\n\
match region(124, 4) {\n    Success { value } => {\n        wide(value)\n        refused(gpuMatMul(value, value, 2, 2, 2))\n    }\n    Error { message: message } => print(message)\n}\n\
match bytes() {\n    Success { value } => print(\"${gpuLength(value)} ${gpuGet(value, 0) ?: small} ${gpuGet(value, 1) ?: small}\")\n    Error { message: message } => print(message)\n}\n\
refused(region(123, 1))\nrefused(region(124, 100000))\nrefused(region(-4, 1))\n"
        .replace("@P@", &path);
    let expected = if cfg!(windows) {
        format!("gpuMapFile: {path}: memory-mapped files are not available on this target\n")
            .repeat(5)
    } else {
        format!(
            "4 0.5 3.0\n4 -1.75 7.0\n8 116 0\n\
             gpuMapFile: {path}: offset is not a multiple of the element width\n\
             gpuMapFile: {path}: the file ends before the region does\n\
             gpuMapFile: {path}: a negative offset\n"
        )
    };
    let program = program("map", "osp", &osp).expect("write map fixture");
    // Metal exists only on macOS; elsewhere `auto` picks whatever device the runtime has.
    let devices: &[&str] = if cfg!(target_os = "macos") {
        &["host", "metal"]
    } else {
        &["host", "auto"]
    };
    for &gpu in devices {
        let (output, stdout, stderr) = finished(run_plain(&program, Some(gpu)), gpu)?;
        assert!(output.status.success(), "{gpu}: {stderr}");
        let unavailable = if cfg!(target_os = "linux") && gpu == "auto" {
            let prefixes = [
                "osprey_matmul32: OpenCL: OpenCL driver unavailable on this machine.",
                "osprey_matmul32: OpenCL: OpenCL found no GPU platform on this machine",
                "osprey_matmul32: OpenCL: OpenCL has no GPU device on this machine",
            ];
            stdout.lines().nth(1).filter(|line| {
                prefixes.iter().any(|prefix| line.starts_with(prefix))
                    && line.ends_with(". Run with OSPREY_GPU=host.")
            })
        } else {
            None
        };
        // Driverless Linux must return the typed error, while GPU-equipped hosts must
        // return the exact product and report the dispatch. Mapping assertions apply to both.
        let refused = unavailable.map(|error| expected.replacen("4 -1.75 7.0", error, 1));
        let reference = refused.as_deref().unwrap_or(&expected);
        assert_eq!(stdout, reference, "{gpu}: {stderr}");
        assert_eq!(stderr.contains("[gpu] metal:"), gpu == "metal", "{stderr}");
        if cfg!(target_os = "linux") {
            let opencl = stderr.contains("[gpu] opencl:");
            assert_eq!(opencl, gpu == "auto" && unavailable.is_none(), "{stderr}");
        }
    }
    std::fs::remove_file(&program)?;
    Ok(())
}
/// [BUILTIN-FILE-BYTES] Both flavors read binary through its NUL bytes: the
/// fixture's 8-byte header prefix is 116 then seven zeros, the F32 `0.5` at
/// byte 124 is `00 00 00 3f`, a span past the end stops at the end, and bad
/// numbers and a missing file are the operation's own errors.
#[test]
fn both_flavors_read_binary_bytes_through_every_nul() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = manifest().join("tests/fixtures/transformer.safetensors");
    let size = std::fs::metadata(&fixture)?.len();
    let path = fixture_literal_path();
    let calls = format!(
        "show(\"head\", readFileBytes(\"{path}\", 0, 8))\n\
         show(\"half\", readFileBytes(\"{path}\", 124, 4))\n\
         show(\"tail\", readFileBytes(\"{path}\", {tail}, 100))\n\
         show(\"past\", readFileBytes(\"{path}\", {size}, 100))\n\
         show(\"negative\", readFileBytes(\"{path}\", -1, 1))\n\
         show(\"missing\", readFileBytes(\"/nonexistent/osprey.bin\", 0, 1))\n",
        tail = size - 2,
    );
    let osp = format!(
        "fn render(value: List<int>, i: int) -> string = match i >= listLength(value) {{\n    true => \"\"\n    false => \" ${{listGet(value, i) ?: -1}}${{render(value, satAdd(i, 1))}}\"\n}}\n\
         fn show(label: string, read: Result<List<int>, string>) = match read {{\n    Success {{ value }} => print(\"${{label}} ${{listLength(value)}}:${{render(value, 0)}}\")\n    Error {{ message: message }} => print(\"${{label}} ${{message}}\")\n}}\n\
         {calls}"
    );
    let python = format!(
        "# osprey: flavor=python\n\n\ndef render(value: list[int], i: int) -> str:\n    if i >= listLength(value):\n        return \"\"\n    else:\n        return f\" {{unwrap_or(listGet(value, i), -1)}}{{render(value, satAdd(i, 1))}}\"\n\n\ndef show(label: str, read: Result[list[int], str]):\n    match read:\n        case Success(value=value):\n            print(f\"{{label}} {{listLength(value)}}:{{render(value, 0)}}\")\n        case Error(message=message):\n            print(f\"{{label}} {{message}}\")\n\n\n\
         {calls}"
    );
    let bytes = std::fs::read(&fixture)?;
    let [first, second] = bytes
        .last_chunk::<2>()
        .ok_or("fixture needs two tail bytes")?;
    let tail = format!("{first} {second}");
    let expected = format!(
        "head 8: 116 0 0 0 0 0 0 0\nhalf 4: 0 0 0 63\ntail 2: {tail}\npast 0:\n\
         negative readFileBytes: {path}: a negative offset\n\
         missing readFileBytes: /nonexistent/osprey.bin: No such file or directory\n"
    );
    for (ext, source) in [("osp", osp), ("py", python)] {
        let path = program("read_bytes", ext, &source).expect("write read bytes fixture");
        let output = run_plain(&path, None);
        drop(std::fs::remove_file(&path));
        let (_, stdout, stderr) = finished(output, ext)?;
        assert_eq!(stdout, expected, "{ext}: {stderr}");
    }
    Ok(())
}
/// The marker a launch site whose kernel has no device form carries.
const GPU_DECLINED: &str = "@osprey_gpu_declined";
