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
       proof-coverage [--repo DIR] crosscheck <report-dir>
Prints one unit's proof coverage as JSON. `ir` reads the rows `ir_lean --coverage`
printed for a program's emitted IR. `repo` writes a report for every workspace
crate, the C runtime and every program a proof gate proves, running the
program through osprey --llvm, mlir-translate, mlir-opt and ir_lean itself,
then fails unless every proved function agrees with the gates' own runs, which
`crosscheck` checks again for saved reports.";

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
        [command, dir] if command == "crosscheck" => {
            let reports = sum::load(&[PathBuf::from(dir)])?;
            crate::crosscheck::check(&repo, &gates::load(&repo)?, &reports)?;
            Ok(format!(
                "proof coverage agrees with every proof gate's run ({} reports)\n",
                reports.len()
            ))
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
    /// The floor file's scopes and proved functions, held exactly.
    Ratchet(Floor),
}

/// [PROOF-COVERAGE-RATCHET] A floor file: each scope (`all`, or a kind: `rust`,
/// `c`, `ir`) is held to exactly its recorded figure, never below it and never
/// above it, so every gain is written down and becomes the floor; and
/// `ir_proved` lists every proved emitted-IR function, so no single proof can
/// be lost even where the percentage would hide it. EMITTED IR is the main
/// goal: a floor without `ir` and `ir_proved` is refused.
struct Floor {
    file: String,
    scopes: Vec<(String, u64)>,
    ir_proved: Vec<String>,
}

/// The scopes a floor file may name.
const SCOPES: [&str; 4] = ["all", "rust", "c", "ir"];
/// The key of the proved emitted-IR functions.
const IR_PROVED: &str = "ir_proved";

fn ratchet(path: &str) -> Result<Gate, String> {
    let bad = |e: String| format!("{path}: {e}");
    let floors: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&read(Path::new(path))?).map_err(|e| bad(e.to_string()))?;
    let mut scopes = Vec::new();
    let mut ir_proved = None;
    for (scope, value) in floors {
        if scope == IR_PROVED {
            ir_proved = Some(proved_list(&value).ok_or_else(|| {
                bad(format!(
                    "{IR_PROVED} is not a sorted list of distinct `<unit> :: <symbol>` strings"
                ))
            })?);
            continue;
        }
        if !SCOPES.contains(&scope.as_str()) {
            return Err(bad(format!(
                "unknown scope {scope}; floors name {} and {IR_PROVED}",
                SCOPES.join(", ")
            )));
        }
        let number = value
            .as_number()
            .ok_or_else(|| bad(format!("{scope} is not a number")))?;
        scopes.push((scope, parse_percent(&number.to_string()).map_err(bad)?));
    }
    let ir_proved = ir_proved
        .ok_or_else(|| bad(format!("names no {IR_PROVED}: emitted IR is the main goal")))?;
    if !scopes.iter().any(|(scope, _)| scope == "ir") {
        return Err(bad(
            "names no ir floor: emitted IR is the main goal".to_owned()
        ));
    }
    Ok(Gate::Ratchet(Floor {
        file: path.to_owned(),
        scopes,
        ir_proved,
    }))
}

/// A JSON list of distinct strings in sorted order, so the floor file has one
/// spelling and a diff shows exactly which proof came or went.
fn proved_list(value: &serde_json::Value) -> Option<Vec<String>> {
    let list: Vec<String> = value
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect::<Option<_>>()?;
    let ordered = list.windows(2).all(|pair| matches!(pair, [a, b] if a < b));
    (ordered && list.iter().all(|p| p.contains(" :: "))).then_some(list)
}

/// Every way the totals fail `gate`.
fn verdicts(gate: &Gate, total: &sum::Total) -> Result<Vec<String>, String> {
    match gate {
        Gate::None => Ok(Vec::new()),
        Gate::Min(floor) => Ok(below("all", total.basis_points, *floor)
            .into_iter()
            .collect()),
        Gate::Ratchet(floor) => {
            let mut failures = Vec::new();
            for (scope, at) in &floor.scopes {
                let points = total
                    .scope_points(scope)
                    .ok_or_else(|| format!("{}: no {scope} units were measured", floor.file))?;
                failures.extend(below(scope, points, *at));
                if points > *at {
                    let now = percent(points);
                    failures.push(format!("proof coverage ({scope}) rose to {now}% above the floor of {}%: lock it in by setting \"{scope}\" to {now} in {}", percent(*at), floor.file));
                }
            }
            for lost in floor
                .ir_proved
                .iter()
                .filter(|p| !total.ir_proved.contains(p))
            {
                failures.push(format!("EMITTED IR PROOF LOST: {lost} is no longer proved; restore its proof, never drop it from {IR_PROVED}"));
            }
            for gained in total
                .ir_proved
                .iter()
                .filter(|p| !floor.ir_proved.contains(p))
            {
                failures.push(format!(
                    "new emitted IR proof {gained}: lock it in by adding it to {IR_PROVED} in {}",
                    floor.file
                ));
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
/// never summed, then fails unless the proved functions agree exactly with
/// what each gate's own run proved ([PROOF-COVERAGE-CROSSCHECK]).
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
    let mut reports = Vec::new();
    for dir in workspace_crates(repo)? {
        reports.push(units::rust_crate(repo, &dir)?);
    }
    reports.push(units::c_library(repo, &repo.join(RUNTIME_DIR), &gates)?);
    for pair in units::gate_programs(&gates) {
        let rows = ir_lean_rows(repo, tools, &pair, &out.join("ir"))?;
        reports.push(units::ir_module(
            &rows,
            &pair.program,
            &pair.memory,
            &gates,
        )?);
    }
    let written = reports
        .iter()
        .map(|r| write(out, r))
        .collect::<Result<Vec<_>, _>>()?;
    crate::crosscheck::check(repo, &gates, &reports)?;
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
    let extra: &[&str] = if pair.allow_declared {
        &["--allow-declared"]
    } else {
        &[]
    };
    run(Command::new(&tools.ir_lean)
        .arg(&generic)
        .arg("Coverage")
        .args(extra)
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
