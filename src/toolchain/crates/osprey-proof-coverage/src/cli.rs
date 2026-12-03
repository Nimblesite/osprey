//! [PROOF-COVERAGE-CLI] The two commands. Each returns its output or an error
//! message; the binaries only print it and set the exit code.

use crate::gates::{self, read};
use crate::report::{parse_percent, percent, Report};
use crate::{sum, units};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `proof-coverage` usage.
pub const MEASURE_USAGE: &str = "\
usage: proof-coverage [--repo DIR] rust <crate-dir>
       proof-coverage [--repo DIR] c <library-dir>
       proof-coverage [--repo DIR] ir <rows.txt> --program <file.osp> --memory <backend>
       proof-coverage [--repo DIR] repo --osprey <osprey> --ir-lean <ir_lean> --mlir-bin <dir> --out <dir>
Prints one unit's proof coverage as JSON. `ir` reads the rows `ir_lean --coverage`
printed for a program's emitted IR. `repo` writes a report for every workspace
crate, the C runtime and every program a proof gate proves, running the
program through osprey --llvm, mlir-translate, mlir-opt and ir_lean itself.";

/// `proof-coverage-sum` usage.
pub const SUM_USAGE: &str = "\
usage: proof-coverage-sum [--min PERCENT | --ratchet FLOOR.json] [--json] <report.json|dir>...
Totals proof coverage across reports, with a subtotal per kind (rust, c, ir);
exits 1 when the total is below --min, or when a scope FLOOR.json names
(`all`, `rust`, `c`, `ir`) differs from its floor (below: coverage fell;
above: write the new figure to FLOOR.json so it becomes the floor).";

/// The C library the `repo` command measures.
const RUNTIME_DIR: &str = "src/toolchain/compiler/runtime";
/// The Cargo workspace the `repo` command measures.
const WORKSPACE_MANIFEST: &str = "src/toolchain/Cargo.toml";

/// Runs `proof-coverage` and returns what it prints.
///
/// # Errors
/// On bad arguments or any failure to read, parse or compile a unit.
pub fn measure(args: &[String]) -> Result<String, String> {
    let (repo, rest) = repo_flag(args)?;
    match rest.as_slice() {
        [command, dir] if command == "rust" => json(&units::rust_crate(&repo, &absolute(dir)?)?),
        [command, dir] if command == "c" => json(&units::c_library(
            &repo,
            &absolute(dir)?,
            &gates::load(&repo)?,
        )?),
        [command, module, flags @ ..] if command == "ir" => {
            let program = flag(flags, "--program")?;
            let memory = flag(flags, "--memory")?;
            json(&units::ir_module(
                &read(Path::new(module))?,
                &program,
                &memory,
                &gates::load(&repo)?,
            )?)
        }
        [command, flags @ ..] if command == "repo" => {
            let tools = Tools {
                osprey: flag(flags, "--osprey")?,
                ir_lean: flag(flags, "--ir-lean")?,
                mlir_bin: PathBuf::from(flag(flags, "--mlir-bin")?),
            };
            whole_repo(&repo, &tools, &PathBuf::from(flag(flags, "--out")?))
        }
        _ => Err(MEASURE_USAGE.to_owned()),
    }
}

/// Runs `proof-coverage-sum`: the table (or JSON) and whether the gate held.
///
/// # Errors
/// On bad arguments, or reports or a ratchet file that cannot be read.
pub fn total(args: &[String]) -> Result<(String, bool), String> {
    let mut gate = Gate::None;
    let mut as_json = false;
    let mut paths = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--min" => gate = Gate::Min(parse_percent(rest.next().ok_or(SUM_USAGE)?)?),
            "--ratchet" => gate = ratchet(rest.next().ok_or(SUM_USAGE)?)?,
            "--json" => as_json = true,
            other if other.starts_with("--") => return Err(SUM_USAGE.to_owned()),
            other => paths.push(PathBuf::from(other)),
        }
    }
    let total = sum::total(&sum::load(&paths)?);
    let out = if as_json {
        serde_json::to_string_pretty(&total).map_err(|e| e.to_string())?
    } else {
        sum::table(&total)
    };
    let failures = verdicts(&gate, &total)?;
    if failures.is_empty() {
        Ok((out, true))
    } else {
        Ok((format!("{out}\n{}\n", failures.join("\n")), false))
    }
}

/// What the totals are held to.
enum Gate {
    /// Nothing.
    None,
    /// The whole total is at least this many basis points.
    Min(u64),
    /// Each scope (`all`, or a kind: `rust`, `c`, `ir`) is exactly the floor
    /// recorded for it in this JSON file: never below it, and never above it
    /// either, so every gain is written down and becomes the floor.
    Ratchet(String, Vec<(String, u64)>),
}

/// The scopes a floor file may name.
const SCOPES: [&str; 4] = ["all", "rust", "c", "ir"];

fn ratchet(path: &str) -> Result<Gate, String> {
    let bad = |e: String| format!("{path}: {e}");
    let floors: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&read(Path::new(path))?).map_err(|e| bad(e.to_string()))?;
    let mut scopes = Vec::new();
    for (scope, value) in floors {
        if !SCOPES.contains(&scope.as_str()) {
            return Err(bad(format!(
                "unknown scope {scope}; floors name {}",
                SCOPES.join(", ")
            )));
        }
        let number = value
            .as_number()
            .ok_or_else(|| bad(format!("{scope} is not a number")))?;
        scopes.push((scope, parse_percent(&number.to_string()).map_err(bad)?));
    }
    if scopes.is_empty() {
        Err(bad("names no floor".to_owned()))
    } else {
        Ok(Gate::Ratchet(path.to_owned(), scopes))
    }
}

/// Every way the totals fail `gate`.
fn verdicts(gate: &Gate, total: &sum::Total) -> Result<Vec<String>, String> {
    match gate {
        Gate::None => Ok(Vec::new()),
        Gate::Min(floor) => Ok(below("all", total.basis_points, *floor)
            .into_iter()
            .collect()),
        Gate::Ratchet(file, floors) => {
            let mut failures = Vec::new();
            for (scope, floor) in floors {
                let points = total
                    .scope_points(scope)
                    .ok_or_else(|| format!("{file}: no {scope} units were measured"))?;
                failures.extend(below(scope, points, *floor));
                if points > *floor {
                    let now = percent(points);
                    failures.push(format!("proof coverage ({scope}) rose to {now}% above the floor of {}%: lock it in by setting \"{scope}\" to {now} in {file}", percent(*floor)));
                }
            }
            Ok(failures)
        }
    }
}

fn below(scope: &str, points: u64, floor: u64) -> Option<String> {
    (points < floor).then(|| {
        format!("proof coverage ({scope}) {}% is below the floor of {}%; it only ratchets up: prove more code, never lower the floor", percent(points), percent(floor))
    })
}

fn absolute(path: &str) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|e| format!("{path}: {e}"))
}

fn repo_flag(args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    match args {
        [first, dir, rest @ ..] if first == "--repo" => Ok((absolute(dir)?, rest.to_vec())),
        _ => Ok((discover_repo()?, args.to_vec())),
    }
}

/// The nearest directory at or above the working directory that holds the
/// proof gates.
fn discover_repo() -> Result<PathBuf, String> {
    let here = absolute(".")?;
    here.ancestors()
        .find(|dir| dir.join(gates::PROOF_MAKEFILE).is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            format!(
                "no {} at or above {}; pass --repo",
                gates::PROOF_MAKEFILE,
                here.display()
            )
        })
}

fn flag(flags: &[String], name: &str) -> Result<String, String> {
    flags
        .iter()
        .position(|f| f == name)
        .and_then(|at| flags.get(at.saturating_add(1)))
        .cloned()
        .ok_or_else(|| format!("missing {name}\n{MEASURE_USAGE}"))
}

fn json(report: &Report) -> Result<String, String> {
    serde_json::to_string_pretty(report)
        .map(|text| text + "\n")
        .map_err(|e| e.to_string())
}

/// Writes one report per workspace crate, the C runtime and each gate program,
/// replacing the reports of an earlier run so a unit that no longer exists is
/// never summed.
fn whole_repo(repo: &Path, tools: &Tools, out: &Path) -> Result<String, String> {
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    for stale in fs::read_dir(out)
        .map_err(|e| format!("{}: {e}", out.display()))?
        .flatten()
    {
        let path = stale.path();
        if path.is_file() && path.extension().is_some_and(|e| e == "json") {
            fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    let gates = gates::load(repo)?;
    let mut written = Vec::new();
    for dir in workspace_crates(repo)? {
        written.push(write(out, &units::rust_crate(repo, &dir)?)?);
    }
    written.push(write(
        out,
        &units::c_library(repo, &repo.join(RUNTIME_DIR), &gates)?,
    )?);
    for pair in units::gate_programs(&gates) {
        let rows = ir_lean_rows(repo, tools, &pair, &out.join("ir"))?;
        written.push(write(
            out,
            &units::ir_module(&rows, &pair.program, &pair.memory, &gates)?,
        )?);
    }
    Ok(written.join("\n") + "\n")
}

/// The directory of every workspace member, from `cargo metadata`.
fn workspace_crates(repo: &Path) -> Result<Vec<PathBuf>, String> {
    let manifest = repo.join(WORKSPACE_MANIFEST);
    let args = [
        "metadata",
        "--no-deps",
        "--format-version",
        "1",
        "--manifest-path",
    ];
    let stdout = run(Command::new("cargo").args(args).arg(&manifest))?;
    let metadata: serde_json::Value =
        serde_json::from_str(&stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("cargo metadata: no packages")?;
    let mut dirs: Vec<PathBuf> = packages
        .iter()
        .filter_map(|p| p.get("manifest_path")?.as_str())
        .filter_map(|m| Path::new(m).parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    Ok(dirs)
}

/// The programs and directory the `repo` command measures emitted IR with.
struct Tools {
    osprey: String,
    ir_lean: String,
    mlir_bin: PathBuf,
}

/// `ir_lean --coverage` over the IR `osprey` emits for one gate program, read
/// through MLIR exactly as the proof gates read it. The intermediate `.ll` and
/// `.mlir` files stay in `work`.
fn ir_lean_rows(
    repo: &Path,
    tools: &Tools,
    pair: &units::GateProgram,
    work: &Path,
) -> Result<String, String> {
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let stem: String = format!("{}-{}", pair.program, pair.memory)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let (ll, imported, generic) = (
        work.join(format!("{stem}.ll")),
        work.join(format!("{stem}.import.mlir")),
        work.join(format!("{stem}.mlir")),
    );
    let emitted = run(Command::new(&tools.osprey)
        .arg(repo.join(&pair.program))
        .arg("--llvm")
        .arg(format!("--memory={}", pair.memory)))?;
    save(&ll, &emitted)?;
    save(
        &imported,
        &run(Command::new(tools.mlir_bin.join("mlir-translate"))
            .arg("--import-llvm")
            .arg(&ll))?,
    )?;
    save(
        &generic,
        &run(Command::new(tools.mlir_bin.join("mlir-opt"))
            .arg("--mlir-print-op-generic")
            .arg(&imported))?,
    )?;
    run(Command::new(&tools.ir_lean)
        .arg(&generic)
        .arg("Coverage")
        .args(&pair.prefixes)
        .arg("--coverage"))
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn run(command: &mut Command) -> Result<String, String> {
    let shown = format!("{command:?}");
    let output = command.output().map_err(|e| format!("{shown}: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{shown} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("{shown}: {e}"))
}

/// Writes `report` as `<out>/<unit as a file name>.json` and returns the path.
fn write(out: &Path, report: &Report) -> Result<String, String> {
    let stem: String = report
        .unit
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = out.join(format!("{stem}.json"));
    fs::write(&path, json(report)?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.display().to_string())
}
