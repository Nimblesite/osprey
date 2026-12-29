//! [PROOF-COVERAGE-CLI] The two commands. Each returns its output or an error
//! message; the binaries only print it and set the exit code.

use crate::gates::{self, read};
use crate::release::{self, Release};
use crate::report::{Function, Report};
use crate::{
    answers, break_ir, breaks, compiled, evidence, features, fitted, generated, history, kinds,
    manifest, projects, signature_check, signatures, sum, table, units,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `proof-coverage` usage.
pub const MEASURE_USAGE: &str = "\
usage: proof-coverage [--repo DIR] rust <crate-dir>
       proof-coverage [--repo DIR] c <library-dir>
       proof-coverage [--repo DIR] osprey <package-dir>
       proof-coverage [--repo DIR] ir <rows.txt> --program <file.osp> --memory <backend>
       proof-coverage [--repo DIR] repo --osprey <osprey> --ir-lean <ir_lean> --mlir-bin <dir> --out <dir>
       proof-coverage [--repo DIR] generated <out-dir>
       proof-coverage [--repo DIR] crosscheck <report-dir>
       proof-coverage [--repo DIR] kinds [--generated]
       proof-coverage [--repo DIR] to-sign
       proof-coverage [--repo DIR] hashes
       proof-coverage [--repo DIR] authors [--check]
       proof-coverage [--repo DIR] code-hash <file.lean>
       proof-coverage [--repo DIR] check-signatures <lines.txt>
       proof-coverage [--repo DIR] apply-break <source.lean> <patch> <function>
       proof-coverage [--repo DIR] breaks <source.lean> <out-dir>
       proof-coverage [--repo DIR] break-ir <gate> <out-dir>
Prints one unit's proof coverage as JSON. `ir` reads the rows `ir_lean --coverage`
printed for a program's emitted IR. `repo` writes a report for every workspace
crate, the C runtime, every Osprey package, every language feature and every
program a proof gate proves, running the program through osprey --llvm,
mlir-translate, mlir-opt and ir_lean itself. It counts a theorem only when the
proof guard answered that it is about the function (target/proof/lemmas), then fails unless every proved function agrees with the gates' own runs, which
`crosscheck` checks again for saved reports. `generated` measures only the code that a build
writes from Lean, and `kinds --generated` only the theorems about it: no theorem about
compiled code is in either. `authors` records who wrote on each proof and its code, because a
squash merge drops the commits that say so, and `--check` fails when that is not up to date.";

/// `proof-coverage-sum` usage.
pub const SUM_USAGE: &str = "\
usage: proof-coverage-sum --table <repo>
       proof-coverage-sum [--ratchet THRESHOLDS.json | --projects THRESHOLDS.json] [--json] <report.json|dir>...
--table prints the short table of the run in <repo>: each score, or why it is not
measured, and exits 1 unless all are. The rest
prints every unit, then the compiler score and the emitted IR score, which are
never added, then what raises neither. --ratchet holds both scores and every
project's formal_verification figures at 30% or more in THRESHOLDS.json exactly
(below: coverage fell; above: write the new figure in); a project's lower
figures are reported only. --projects prints the measured figures as JSON for
scripts/proof/record-proof-floors.py to write in.";

/// The C library the `repo` command measures.
pub(crate) const RUNTIME_DIR: &str = "src/toolchain/compiler/runtime";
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
        [command, dir] if command == "osprey" => json(&generated::package(&repo, &absolute(dir)?)?),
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
        [command, source, out] if command == "breaks" => {
            let lean = generated::without_comments(&read(&repo.join(source))?);
            let imported = generated::imported(&repo, &manifest::load(&repo)?, &lean)?;
            breaks::write(Path::new(source), &lean, &imported, Path::new(out))
        }
        [command, name, out] if command == "break-ir" => {
            let gates = gates::load(&repo)?;
            let release = Release::load(&repo, &gates)?;
            let gate = gates
                .iter()
                .find(|g| g.name == *name)
                .ok_or_else(|| format!("no gate {name}"))?;
            break_ir::write(&repo, gate, &release, Path::new(out))
        }
        [command, out] if command == "generated" => generated_code(&repo, Path::new(out)),
        [command, only @ ..] if command == "kinds" && matches!(only, [] | [_]) => {
            let judged = match only {
                [] => kinds::judge(&repo, &gates::load(&repo)?)?,
                [flag] if flag == "--generated" => kinds::judge_generated(&repo)?,
                _ => return Err(MEASURE_USAGE.to_owned()),
            };
            let wrong = judged.iter().any(|j| j.fault().is_some());
            let text = kinds::text(&judged);
            if wrong {
                Err(text)
            } else {
                Ok(text)
            }
        }
        [command, file] if command == "code-hash" => {
            let lean = generated::without_comments(&read(Path::new(file))?);
            signatures::hash(&repo, &lean).map(|hash| hash + "\n")
        }
        [command, lines] if command == "check-signatures" => {
            match signature_check::of(&repo, &read(Path::new(lines))?)? {
                (text, true) => Ok(text),
                (text, false) => Err(text),
            }
        }
        [command, source, patch, function] if command == "apply-break" => fitted::apply(
            &read(&repo.join(source))?,
            &read(&repo.join(patch))?,
            function,
        ),
        [command] if command == "authors" => history::record(&repo),
        [command, check] if command == "authors" && check == "--check" => history::check(&repo),
        [command] if command == "hashes" => kinds::hashes(&repo),
        [command] if command == "to-sign" => {
            let gates = gates::load(&repo)?;
            kinds::to_sign(&repo, &gates)
        }
        [command, dir] if command == "crosscheck" => {
            let reports = sum::load(&[PathBuf::from(dir)])?;
            let gates = answers::confirmed(&repo, &gates::load(&repo)?)?;
            crate::crosscheck::check(&repo, &gates, &reports)?;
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
    if let [flag, repo] = args
        && flag == "--table"
    {
        return table::of(&absolute(repo)?);
    }
    let mut gate = Gate::None;
    let mut as_json = false;
    let mut paths = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--ratchet" => gate = Gate::Ratchet(rest.next().ok_or(SUM_USAGE)?.clone()),
            "--projects" => gate = Gate::Projects(rest.next().ok_or(SUM_USAGE)?.clone()),
            "--json" => as_json = true,
            other if other.starts_with("--") => return Err(SUM_USAGE.to_owned()),
            other => paths.push(PathBuf::from(other)),
        }
    }
    let reports = sum::load(&paths)?;
    let total = sum::total(&reports)?;
    let out = if as_json {
        serde_json::to_string_pretty(&total).map_err(|e| e.to_string())?
    } else {
        sum::table(&total)
    };
    match gate {
        Gate::None => Ok((out, true)),
        Gate::Ratchet(file) => ratchet(&file, out, &reports),
        Gate::Projects(file) => {
            let measured = projects::measure(&projects::load(&file)?, &reports)?;
            let rows = serde_json::to_string_pretty(&measured).map_err(|e| e.to_string())?;
            Ok((rows, true))
        }
    }
}

/// What the totals are held to.
enum Gate {
    /// Nothing.
    None,
    /// [PROOF-COVERAGE-RATCHET] Every project figure in this thresholds file.
    Ratchet(String),
    /// Only measure every project figure in this thresholds file.
    Projects(String),
}

/// [PROOF-COVERAGE-RATCHET] The table, then every way the file and the
/// measurement disagree.
fn ratchet(file: &str, out: String, reports: &[Report]) -> Result<(String, bool), String> {
    let record = projects::load(file)?;
    let failures = projects::failures(file, &record, &projects::measure(&record, reports)?);
    let mut text = out;
    for line in &failures {
        text = format!("{text}\n{line}");
    }
    Ok((format!("{text}\n"), failures.is_empty()))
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
        .find(|dir| dir.join(gates::TABLE).is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            format!(
                "no {} at or above {}; pass --repo",
                gates::TABLE,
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

/// Writes one report per workspace crate, the C runtime, each package, the
/// language features and each gate program,
/// replacing the reports of an earlier run so a unit that no longer exists is
/// never summed, then fails unless the proved functions agree exactly with
/// what each gate's own run proved ([PROOF-COVERAGE-CROSSCHECK]).
/// Writes a report for everything that a build writes from Lean, with all the
/// code of its project beside it. No theorem about compiled code counts here.
fn generated_code(repo: &Path, out: &Path) -> Result<String, String> {
    empty(out)?;
    let run_name = evidence::run(repo)?;
    let mut reports = Vec::new();
    for dir in workspace_crates(repo)? {
        reports.push(units::rust_crate(repo, &dir)?);
    }
    reports.push(units::c_library(repo, &repo.join(RUNTIME_DIR), &[])?);
    reports.extend(generated::packages(repo)?);
    reports.push(generated::editor(repo)?);
    save_reports(reports, &run_name, out)
}

/// Writes every report of the run and lists the files.
fn save_reports(mut reports: Vec<Report>, run_name: &str, out: &Path) -> Result<String, String> {
    for report in &mut reports {
        run_name.clone_into(&mut report.run);
    }
    let written = reports
        .iter()
        .map(|r| write(out, r))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(written.join("\n") + "\n")
}

/// The folder `out` without the reports of an earlier run.
fn empty(out: &Path) -> Result<(), String> {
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
    Ok(())
}

fn whole_repo(repo: &Path, tools: &Tools, out: &Path) -> Result<String, String> {
    empty(out)?;
    let run_name = evidence::run(repo)?;
    let gates = answers::confirmed(repo, &gates::load(repo)?)?;
    let mut reports = Vec::new();
    for dir in workspace_crates(repo)? {
        reports.push(units::rust_crate(repo, &dir)?);
    }
    let release = Release::load(repo, &gates)?;
    let runtime = units::c_library(repo, &repo.join(RUNTIME_DIR), &gates)?;
    let mut runtime = release::confirmed(runtime, &release);
    let compiled = |f: &&mut Function| !generated::is_generated(f);
    for function in runtime.functions.iter_mut().filter(compiled) {
        let name = function.name.clone();
        compiled::hold(repo, &gates, function, &name)?;
    }
    reports.push(runtime.recomputed());
    reports.extend(generated::packages(repo)?);
    reports.push(generated::editor(repo)?);
    reports.push(features::report(
        repo,
        &osprey_types::builtin_names(),
        &gates,
    )?);
    for pair in units::gate_programs(&gates) {
        let rows = ir_lean_rows(repo, tools, &pair, &out.join("ir"))?;
        let mut program = units::ir_module(&rows, &pair.program, &pair.memory, &gates)?;
        for function in &mut program.functions {
            let name = function.name.clone();
            compiled::hold(repo, &gates, function, &name)?;
        }
        reports.push(program.recomputed());
    }
    crate::crosscheck::check(repo, &gates, &reports)?;
    save_reports(reports, &run_name, out)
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
