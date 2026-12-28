//! [PROOF-COVERAGE-OWN-CHECK] Which proofs are about which compiled functions.
//!
//! The answer is in the score tool's own table, `scripts/proof/compiled-proofs.txt`,
//! and what the tool found out about each line in `scripts/proof/compiled-proofs.sh`.
//! No proof gate says anything here: not its script, its output or its result.
//! A function that a line lists but no theorem names is not verified.

use crate::any_input::{settled, Settled};
use crate::manifest::{self, Entry};
use std::fs;
use std::path::Path;

/// The lines that say which proofs speak of which functions.
pub const TABLE: &str = "scripts/proof/compiled-proofs.txt";
/// Where the tool's own check keeps what it compiled and translated.
const OUT: &str = "target/proof/compiled";
/// The C sources of the runtime.
const RUNTIME_DIR: &str = "src/toolchain/compiler/runtime";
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
        /// The IR this run compiled it to: always `<out>/shipped.ll`.
        ir: String,
        /// Whether it is compiled for Windows. The archives of this machine
        /// say nothing about that, so no function of the report rests on it.
        windows: bool,
    },
    /// Functions of an Osprey program's emitted IR, selected by prefix.
    Program {
        /// The `.osp` program, relative to the repository root.
        program: String,
        /// The `--memory` backend it is compiled under.
        memory: String,
        /// The `ir_lean` function prefixes.
        prefixes: Vec<String>,
        /// The IR this run compiled it to: always `<out>/shipped.ll`.
        ir: String,
        /// Whether it is compiled for wasm32.
        wasm: bool,
        /// Whether the gate passes `--allow-declared` to `ir_lean`.
        allow_declared: bool,
    },
}

/// One proof gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// Its name in the table: `arc-ir-lean`.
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
    pub emitted: Vec<String>,
    /// The Lean modules it proves, relative to the repository root.
    pub modules: Vec<String>,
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

    /// The runtime C file this gate proves, and the IR its run compiled it to.
    #[must_use]
    pub fn runtime(&self) -> Option<(&str, &str)> {
        match &self.target {
            Target::Runtime { file, ir, .. } => Some((file, ir)),
            Target::Program { .. } => None,
        }
    }

    /// Whether this gate is about the C runtime as clang compiles it for Windows.
    #[must_use]
    pub fn for_windows(&self) -> bool {
        matches!(self.target, Target::Runtime { windows: true, .. })
    }

    /// The IR that this gate's run compiled, whole.
    #[must_use]
    pub fn ir(&self) -> &str {
        match &self.target {
            Target::Runtime { ir, .. } | Target::Program { ir, .. } => ir,
        }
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

/// Every gate of the score tool's own table [PROOF-COVERAGE-OWN-CHECK].
///
/// # Errors
/// When the table, the manifest or a Lean module cannot be read, or a line is
/// not one this reader understands.
pub fn load(repo: &Path) -> Result<Vec<Gate>, String> {
    let entries = manifest::load(repo)?;
    read(&repo.join(TABLE))?
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|line| gate(repo, &entries, line).map_err(|e| format!("{TABLE}: {e}: {line}")))
        .collect()
}

/// The gate on one line: `name | Lean module | what is compiled | functions | proofs`.
fn gate(repo: &Path, entries: &[Entry], line: &str) -> Result<Gate, String> {
    let fields: Vec<&str> = line.split(" | ").map(str::trim).collect();
    let [name, module, compiled, functions, proofs] = fields.as_slice() else {
        return Err("not `gate | module | compiled | functions | proofs`".to_owned());
    };
    let out = format!("{OUT}/{name}");
    let words =
        |list: &str| -> Vec<String> { list.split_whitespace().map(str::to_owned).collect() };
    let functions = words(functions);
    if functions.is_empty() || words(proofs).is_empty() {
        return Err("it names no function or no proof".to_owned());
    }
    let ir = format!("{out}/shipped.ll");
    let target = target(&words(compiled), functions, ir)?;
    let (mut theorems, mut found) = (String::new(), Vec::new());
    let modules: Vec<String> = words(proofs)
        .iter()
        .map(|m| format!("{LEAN_DIR}/{m}.lean"))
        .collect();
    for (path, module) in modules.iter().zip(words(proofs)) {
        manifest::require_ir_proof(entries, path)?;
        let lean = read(&repo.join(path))?;
        theorems.push_str(&self::theorems(&lean));
        found.extend(
            declarations(&lean)
                .iter()
                .filter_map(|d| settled(&module, d)),
        );
    }
    Ok(Gate {
        name: (*name).to_owned(),
        target,
        theorems,
        settled: found,
        emitted: vec![format!("{out}/emitted/{module}.lean")],
        modules,
    })
}

/// The C file of `bin/<file>.o` of the runtime archives.
fn c_file(object: &str) -> Result<String, String> {
    let file = object
        .strip_prefix("bin/")
        .and_then(|o| o.strip_suffix(".o"));
    let name = file
        .and_then(|f| f.rsplit('/').next())
        .ok_or("not bin/<file>.o")?;
    Ok(format!("{RUNTIME_DIR}/{name}.c"))
}

/// `bin/<file>.o [windows]` of the runtime archives, or `<program> <memory> [wasm32]`.
fn target(compiled: &[String], functions: Vec<String>, ir: String) -> Result<Target, String> {
    match compiled {
        [] => Err("nothing is compiled".to_owned()),
        [object, rest @ ..] if rest.is_empty() || object.starts_with("bin/") => {
            if !rest.iter().all(|w| w == "windows") {
                return Err("not bin/<file>.o [windows]".to_owned());
            }
            Ok(Target::Runtime {
                file: c_file(object)?,
                functions,
                ir,
                windows: !rest.is_empty(),
            })
        }
        [program, rest @ ..] => Ok(Target::Program {
            program: program.clone(),
            memory: rest.first().cloned().unwrap_or_default(),
            wasm: rest.iter().any(|w| w == "wasm32"),
            allow_declared: functions.iter().any(|f| f == "--allow-declared"),
            prefixes: functions
                .into_iter()
                .filter(|f| !f.starts_with("--"))
                .collect(),
            ir,
        }),
    }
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
