//! Select the callable mobile C boundary from the compiled program.

use super::{
    c_signature, defines, export, reject_clashes, Export, ExportScope, HostAbi, Import, Program,
    ProgramTypes, Stmt, SOURCE_MAIN,
};

/// Derive the host ABI of `program` from its resolved types and the IR codegen
/// emitted for it. A generic function is inlined at each call site and has no
/// symbol, so it has no C signature either; every function that does have one
/// must have been defined.
///
/// # Errors
///
/// A scalar function codegen did not define is refused by name. Two functions
/// whose C names coincide (`app::x_y` and `app_x::y`), or an export whose name
/// an import already takes, would silently shadow one another at link time, so
/// the ABI refuses to be generated.
#[cfg(test)]
pub(super) fn host_abi(
    program: &Program,
    types: &ProgramTypes,
    ir: &str,
) -> Result<HostAbi, String> {
    host_abi_scoped(program, types, ir, &ExportScope::EntrySource(None))
}

/// The boundary of `program` from a solve of its own, for callers with no gate.
#[cfg(test)]
pub(super) fn host_abi_scoped(
    program: &Program,
    types: &ProgramTypes,
    ir: &str,
    scope: &ExportScope,
) -> Result<HostAbi, String> {
    let checked = osprey_types::check_and_publish(program).map_err(|e| joined(&e))?;
    host_abi_selected(program, types, checked.library_exports(), ir, scope)
}

/// Every effect an export of `program` leaves to its host, at the function that
/// leaves it. A C caller installs no handler. [IOS-HOST-ABI] [ANDROID-HOST-ABI]
pub(crate) fn unhandled_exports(
    program: &Program,
    checked: &osprey_types::CheckedProgram,
    target: &crate::target::Target,
    scope: &ExportScope,
) -> Vec<osprey_types::TypeError> {
    let exports: Vec<_> = program
        .statements
        .iter()
        .filter_map(|statement| function_export(statement, checked.types(), scope))
        .collect();
    let mut errors = left_to_host(checked.library_exports(), &exports);
    for error in &mut errors {
        error.message = refusal(target, &error.message);
    }
    errors
}

/// The effects `proof` found unhandled in `exports`.
fn left_to_host(
    proof: &osprey_types::LibraryExports,
    exports: &[Export],
) -> Vec<osprey_types::TypeError> {
    let symbols: Vec<_> = exports.iter().map(|e| e.symbol.as_str()).collect();
    proof.errors(&symbols)
}

/// How every refusal of the C boundary starts, so it names the target.
pub(super) fn refusal(target: &crate::target::Target, reason: &str) -> String {
    format!("target `{}` C ABI: {reason}", target.name)
}

pub(super) fn host_abi_selected(
    program: &Program,
    types: &ProgramTypes,
    proof: &osprey_types::LibraryExports,
    ir: &str,
    scope: &ExportScope,
) -> Result<HostAbi, String> {
    let (exports, undefined): (Vec<_>, Vec<_>) = program
        .statements
        .iter()
        .filter_map(|statement| function_export(statement, types, scope))
        .partition(|export| defines(ir, &export.symbol));
    reject_undefined(proof, &undefined)?;
    let imports = program
        .statements
        .iter()
        .map(|statement| extern_import(statement, types))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    let abi = HostAbi { exports, imports };
    reject_clashes(&abi, program, ir)?;
    let errors = left_to_host(proof, &abi.exports);
    if errors.is_empty() {
        Ok(abi)
    } else {
        Err(joined(&errors))
    }
}

/// A scalar function codegen emitted no definition for would be missing from
/// the archive and header with no diagnostic, so the build fails and names it
/// -- with the effect check's reason when there is one (#281).
fn reject_undefined(
    proof: &osprey_types::LibraryExports,
    undefined: &[Export],
) -> Result<(), String> {
    if undefined.is_empty() {
        return Ok(());
    }
    let mut reasons: Vec<String> = left_to_host(proof, undefined)
        .into_iter()
        .map(|error| error.message)
        .collect();
    for export in undefined {
        let named = format!("library export `{}`", export.symbol);
        if !reasons.iter().any(|reason| reason.contains(&named)) {
            reasons.push(format!(
                "{named} has a C signature but codegen emitted no definition for it"
            ));
        }
    }
    Err(reasons.join("\n"))
}

pub(super) fn joined(errors: &[osprey_types::TypeError]) -> String {
    errors
        .iter()
        .map(|error| error.message.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn function_export(statement: &Stmt, types: &ProgramTypes, scope: &ExportScope) -> Option<Export> {
    let Stmt::Function {
        name,
        parameters,
        position,
        ..
    } = statement
    else {
        return None;
    };
    // What a flavor bundles into a program is declared in the compiler's own
    // source, whatever line of it a position names.
    if !scope.publishes(*position) || name == SOURCE_MAIN || osprey_types::is_bundled(name) {
        return None;
    }
    let names = parameters.iter().map(|p| p.name.as_str());
    c_signature(types, name, names).map(|(params, ret)| export(name, params, ret))
}

fn extern_import(statement: &Stmt, types: &ProgramTypes) -> Result<Option<Import>, String> {
    let Stmt::Extern {
        name, parameters, ..
    } = statement
    else {
        return Ok(None);
    };
    let names = parameters.iter().map(|p| p.name.as_str());
    let (params, ret) = c_signature(types, name, names).ok_or_else(|| format!(
        "extern `{name}` has an unsupported C ABI signature: parameters must be int, float, bool, string or Ptr; returns may also be Unit"
    ))?;
    Ok(Some(Import {
        symbol: name.clone(),
        params,
        ret,
    }))
}
