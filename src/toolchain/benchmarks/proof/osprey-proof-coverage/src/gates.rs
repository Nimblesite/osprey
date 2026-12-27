//! [PROOF-COVERAGE-GATES] What each CI proof gate verifies, read from the gate
//! scripts themselves so the measure can never drift from what CI proves.
//!
//! A gate is a `scripts/proof/<gate>.sh` that `scripts/make/proof.mk` runs. It
//! verifies a function when it translates that function's compiled IR to Lean
//! (`llvm-extract --func=<name>` from one runtime C file, or an `ir_lean`
//! function prefix over an Osprey program's `--llvm` output) and a `theorem` in
//! one of the Lean modules it proves names that function. A function the gate
//! translates but no theorem names is not verified.

use crate::any_input::{settled, Settled};
use crate::manifest;
use std::fs;
use std::path::Path;

/// The make file whose recipes run the proof gates in CI.
pub const PROOF_MAKEFILE: &str = "scripts/make/proof.mk";
/// Where the gate scripts live.
pub const GATE_DIR: &str = "scripts/proof";
/// Where the Lean proof modules live.
pub const LEAN_DIR: &str = "src/toolchain/benchmarks/proof/tools";

/// What a gate translates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Functions extracted from one compiled runtime C file.
    Runtime {
        /// The C file, relative to the repository root.
        file: String,
        /// The `--func` names.
        functions: Vec<String>,
    },
    /// Functions of an Osprey program's emitted IR, selected by prefix.
    Program {
        /// The `.osp` program, relative to the repository root.
        program: String,
        /// The `--memory` backend it is compiled under.
        memory: String,
        /// The `ir_lean` function prefixes.
        prefixes: Vec<String>,
        /// Whether the gate passes `--allow-declared` to `ir_lean`.
        allow_declared: bool,
    },
}

/// One proof gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// The script's stem: `arc-ir-lean`.
    pub name: String,
    /// What it translates.
    pub target: Target,
    /// The text of every `theorem` in the Lean modules it proves, and of
    /// every declaration those theorems reach.
    pub theorems: String,
    /// What those theorems settle for every input [PROOF-COVERAGE-ANY-INPUT].
    pub settled: Vec<Settled>,
    /// Where its run writes the Lean `ir_lean` translated, relative to the
    /// repository root: `<out>/emitted/<Namespace>.lean`.
    pub emitted: String,
}

impl Gate {
    /// Whether one of this gate's theorems names any of `lean_names`.
    #[must_use]
    pub fn names(&self, lean_names: &[String]) -> bool {
        lean_names
            .iter()
            .any(|name| self.theorems.contains(&format!("«{name}»")))
    }

    /// Whether one of this gate's theorems settles a function of any of these
    /// names, with parameters of these types, for every input.
    #[must_use]
    pub fn settles(&self, lean_names: &[String], types: &[String]) -> bool {
        self.settled
            .iter()
            .any(|s| lean_names.contains(&s.name) && s.fits(types))
    }

    /// Whether this gate selects the function `name` of `program`'s IR under
    /// `memory`.
    #[must_use]
    pub fn selects(&self, program: &str, memory: &str, name: &str) -> bool {
        match &self.target {
            Target::Program {
                program: p,
                memory: m,
                prefixes,
                ..
            } => {
                p == program && m == memory && prefixes.iter().any(|x| name.starts_with(x.as_str()))
            }
            Target::Runtime { .. } => false,
        }
    }
}

/// Every gate CI runs that translates code to Lean.
///
/// # Errors
/// When the make file, a gate script or a Lean module cannot be read, or a
/// gate script's shape is not one this reader understands.
pub fn load(repo: &Path) -> Result<Vec<Gate>, String> {
    let makefile = read(&repo.join(PROOF_MAKEFILE))?;
    let mut gates = Vec::new();
    for name in run_scripts(&makefile) {
        let script = read(&repo.join(GATE_DIR).join(format!("{name}.sh")))?;
        if let Some(target) = target(&script).map_err(|e| format!("{name}.sh: {e}"))? {
            let (theorems, settled) =
                theorem_text(repo, &script).map_err(|e| format!("{name}.sh: {e}"))?;
            let emitted = emitted_path(&script).map_err(|e| format!("{name}.sh: {e}"))?;
            gates.push(Gate {
                name,
                target,
                theorems,
                settled,
                emitted,
            });
        }
    }
    Ok(gates)
}

/// The stems of every `bash scripts/proof/<stem>.sh` a recipe runs.
fn run_scripts(makefile: &str) -> Vec<String> {
    let mut names: Vec<String> = makefile
        .split("scripts/proof/")
        .skip(1)
        .filter_map(|rest| rest.split_once(".sh").map(|(stem, _)| stem.to_owned()))
        .filter(|stem| stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// What `script` translates to Lean, if it runs `ir_lean` at all.
fn target(script: &str) -> Result<Option<Target>, String> {
    let Some(call) = ir_lean_call(script) else {
        return Ok(None);
    };
    let functions = extracted(script);
    if !functions.is_empty() {
        return runtime_file(script).map(|file| Some(Target::Runtime { file, functions }));
    }
    let program = assignment(script, "program").ok_or("ir_lean without --func or a program")?;
    let memory =
        program_memory(script).ok_or("the program is never compiled with --llvm --memory=")?;
    let allow_declared = call.iter().any(|arg| arg == "--allow-declared");
    let prefixes: Vec<String> = call
        .into_iter()
        .filter(|arg| !arg.starts_with("--"))
        .collect();
    if prefixes.is_empty() {
        return Err("ir_lean over a whole program names no function prefix".to_owned());
    }
    Ok(Some(Target::Program {
        program,
        memory,
        prefixes,
        allow_declared,
    }))
}

/// Where the script's own run writes its translated Lean module: the
/// `translate` call into `$out/emitted`, under the `ir_lean` namespace.
fn emitted_path(script: &str) -> Result<String, String> {
    let out = assignment(script, "out").ok_or("no out=\"$root/...\" directory")?;
    if !script
        .lines()
        .any(|l| l.trim() == "translate \"$out/emitted.ll\" \"$out/emitted\"")
    {
        return Err("its run does not translate into $out/emitted".to_owned());
    }
    let namespace = ir_lean_namespace(script).ok_or("ir_lean without a namespace")?;
    Ok(format!("{out}/emitted/{namespace}.lean"))
}

fn ir_lean_namespace(script: &str) -> Option<String> {
    let line = script
        .lines()
        .find(|l| l.contains("\"$out/ir_lean\" \"$dir/emitted.mlir\""))?;
    let word = line
        .split("\"$dir/emitted.mlir\"")
        .nth(1)?
        .split_whitespace()
        .next()?;
    Some(word.to_owned())
}

/// The arguments after the namespace of the script's `ir_lean` translation.
fn ir_lean_call(script: &str) -> Option<Vec<String>> {
    let line = script
        .lines()
        .find(|l| l.contains("\"$out/ir_lean\" \"$dir/emitted.mlir\""))?;
    let args = line
        .split("\"$dir/emitted.mlir\"")
        .nth(1)?
        .split('>')
        .next()?;
    Some(
        args.split_whitespace()
            .skip(1)
            .map(|a| a.trim_matches(['\'', '"']).to_owned())
            .collect(),
    )
}

fn flag_values(script: &str, flag: &str) -> Vec<String> {
    script
        .split(flag)
        .skip(1)
        .filter_map(|rest| rest.split(|c: char| c.is_whitespace() || c == '"').next())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The functions the script extracts: each `--func=<name>`, or the names in its
/// `functions=(...)` array where it passes the whole array that way.
fn extracted(script: &str) -> Vec<String> {
    let listed = script
        .contains("\"${functions[@]/#/--func=}\"")
        .then(|| script.split_once("functions=(")?.1.split(')').next())
        .flatten();
    listed.map_or_else(
        || flag_values(script, "--func="),
        |names| names.split_whitespace().map(str::to_owned).collect(),
    )
}

/// The one runtime C file the script compiles to IR for extraction.
fn runtime_file(script: &str) -> Result<String, String> {
    let dir = assignment(script, "runtime").ok_or("--func without a runtime directory")?;
    let whole_commands = script.replace("\\\n", " ");
    let compiled: Vec<&str> = whole_commands
        .lines()
        .filter(|l| l.contains("-emit-llvm") && l.contains("\"$runtime/"))
        .filter_map(|l| l.split("\"$runtime/").nth(1)?.split('"').next())
        .collect();
    match compiled.as_slice() {
        [file] => Ok(format!("{dir}/{file}")),
        _ => Err(format!(
            "--func with {} compiled runtime files, not one",
            compiled.len()
        )),
    }
}

/// The repository-relative value of `name="$root/<value>"`.
fn assignment(script: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=\"$root/");
    let line = script
        .lines()
        .find_map(|l| l.trim().strip_prefix(&prefix))?;
    line.split('"').next().map(str::to_owned)
}

fn program_memory(script: &str) -> Option<String> {
    let line = script
        .lines()
        .find(|l| l.contains("\"$program\" --llvm --memory="))?;
    flag_values(line, "--memory=").into_iter().next()
}

/// Every `theorem` of the Lean modules the script proves (`prove_module`). Each
/// has to be about emitted IR [PROOF-COVERAGE-KINDS]: a model is an error.
fn theorem_text(repo: &Path, script: &str) -> Result<(String, Vec<Settled>), String> {
    let modules = proved_modules(script);
    if modules.is_empty() {
        return Err("no prove_module Lean module".to_owned());
    }
    let entries = manifest::load(repo)?;
    let mut text = String::new();
    let mut found = Vec::new();
    for module in modules {
        let path = format!("{LEAN_DIR}/{module}.lean");
        manifest::require_ir_proof(&entries, &path)?;
        let lean = read(&repo.join(path))?;
        text.push_str(&theorems(&lean));
        found.extend(
            declarations(&lean)
                .iter()
                .filter_map(|d| settled(&module, d)),
        );
    }
    Ok((text, found))
}

/// The modules named by `prove_module`: a fixed `X.lean` in its definition, or
/// the module argument of a call (`prove_module "$dir" X`).
fn proved_modules(script: &str) -> Vec<String> {
    let mut modules: Vec<String> = script
        .lines()
        .filter(|l| l.contains("prove_module"))
        .flat_map(|l| {
            l.split_whitespace()
                .map(|w| w.trim_matches(['"', ';']))
                .collect::<Vec<_>>()
        })
        .filter_map(|w| {
            w.strip_suffix(".lean")
                .map_or_else(|| module_argument(w), |m| Some(m.to_owned()))
        })
        .filter(|m| m.bytes().all(|b| b.is_ascii_alphanumeric()) && !m.is_empty())
        .collect();
    modules.sort();
    modules.dedup();
    modules
}

fn module_argument(word: &str) -> Option<String> {
    let capital = word.starts_with(|c: char| c.is_ascii_uppercase());
    (capital && word.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| word.to_owned())
}

/// The text of every top-level `theorem` in `lean` and of every declaration
/// a theorem reaches by name, transitively: a theorem stated through a helper
/// `def` still names the function the helper runs.
#[must_use]
pub fn theorems(lean: &str) -> String {
    let declarations = declarations(lean);
    let mut reached: Vec<bool> = declarations.iter().map(|d| d.kind == "theorem").collect();
    let mut grew = true;
    while grew {
        let text: String = declarations
            .iter()
            .zip(&reached)
            .filter(|(_, r)| **r)
            .map(|(d, _)| d.text.as_str())
            .collect();
        let before = reached.iter().filter(|r| **r).count();
        for (declaration, reach) in declarations.iter().zip(reached.iter_mut()) {
            *reach = *reach || mentions(&text, &declaration.name);
        }
        grew = reached.iter().filter(|r| **r).count() > before;
    }
    declarations
        .into_iter()
        .zip(reached)
        .filter(|(_, r)| *r)
        .map(|(d, _)| d.text)
        .collect()
}

/// One top-level Lean declaration.
pub(crate) struct Declaration {
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) text: String,
}

/// The top-level declarations: each starts at a column-0 line and runs over
/// the indented or blank lines after it.
pub(crate) fn declarations(lean: &str) -> Vec<Declaration> {
    let mut found: Vec<Declaration> = Vec::new();
    for line in lean.lines() {
        let starts = !line.is_empty() && !line.starts_with(char::is_whitespace);
        match found.last_mut() {
            Some(last) if !starts => {
                last.text.push_str(line);
                last.text.push('\n');
            }
            _ => found.push(header(line)),
        }
    }
    found
}

/// A declaration's kind and name from its first line, past attributes and
/// modifiers; an empty kind for anything that declares nothing.
fn header(line: &str) -> Declaration {
    const KINDS: [&str; 7] = [
        "theorem",
        "lemma",
        "def",
        "abbrev",
        "instance",
        "structure",
        "inductive",
    ];
    let mut words = line.split_whitespace().skip_while(|w| !KINDS.contains(w));
    let kind = words.next().unwrap_or_default().to_owned();
    let name = words.next().unwrap_or_default().to_owned();
    Declaration {
        kind: if kind == "lemma" {
            "theorem".to_owned()
        } else {
            kind
        },
        name,
        text: format!("{line}\n"),
    }
}

/// Whether `text` uses `name` as a whole identifier.
pub(crate) fn mentions(text: &str, name: &str) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '\'' || c == '.';
    !name.is_empty()
        && text.match_indices(name).any(|(at, _)| {
            let before = text.get(..at).and_then(|t| t.chars().next_back());
            let after = text
                .get(at.saturating_add(name.len())..)
                .and_then(|t| t.chars().next());
            !before.is_some_and(ident) && !after.is_some_and(ident)
        })
}

/// A file's text.
///
/// # Errors
/// When it cannot be read.
pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}
