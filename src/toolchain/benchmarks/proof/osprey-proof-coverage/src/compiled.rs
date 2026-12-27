//! What a theorem about compiled code has to survive in this run before it
//! counts, whether the code is C of the runtime or what Osprey emits.
//!
//! - [PROOF-COVERAGE-DESCRIBED] The code calls nothing that its module only
//!   declares. The theorem runs such a call by a description of it in Lean, and
//!   that the shipped function does what the description says is an assumption.
//! - [PROOF-COVERAGE-BROKEN] Breaking the code makes the theorem false.

use crate::breaks;
use crate::evidence;
use crate::gates::Gate;
use crate::ir_text::Module;
use crate::report::Function;
use std::path::Path;

/// Refuses the proofs of `function` that this run does not back. `symbol` is the
/// function in the gates' IR.
///
/// # Errors
/// When the IR of a gate is not from this run.
pub fn hold(
    repo: &Path,
    gates: &[Gate],
    function: &mut Function,
    symbol: &str,
) -> Result<(), String> {
    described(repo, gates, function, symbol)?;
    breaks::hold_compiled(repo, gates, function, symbol)
}

/// Refuses the proofs of `function` when what it runs is not all in the IR that
/// they are about, and says what is only described.
///
/// # Errors
/// When the IR of a gate is not from this run.
pub fn described(
    repo: &Path,
    gates: &[Gate],
    function: &mut Function,
    symbol: &str,
) -> Result<(), String> {
    let about: Vec<&Gate> = gates
        .iter()
        .filter(|g| function.proved_by(&g.name))
        .collect();
    for gate in about {
        if let Some(why) = refusal(repo, gate, symbol)? {
            function.refuse(why);
        }
    }
    Ok(())
}

/// Why a theorem about `symbol` in the IR of `gate` rests on more than that IR,
/// or nothing when it does not.
///
/// # Errors
/// When the IR of the gate is not from this run.
pub fn refusal(repo: &Path, gate: &Gate, symbol: &str) -> Result<Option<String>, String> {
    let name = symbol.split('(').next().unwrap_or_default();
    let module = Module::parse(&evidence::read(repo, gate.ir())?);
    let Some(calls) = module.only_declared(name) else {
        return Ok(Some(format!("{} has no function {name}", gate.ir())));
    };
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    Ok((!calls.is_empty()).then(|| {
        format!(
            "it runs {}, which the theorem only describes",
            calls.join(", ")
        )
    }))
}
