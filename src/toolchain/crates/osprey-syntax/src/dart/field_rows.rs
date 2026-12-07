//! [FLAVOR-DART-FIELD-ROWS] A Dart function-typed instance field lowers with
//! the closed empty effect row `![]` ([EFFECTS-FIELD-ROWS]), so a call through
//! the field is provably pure wherever the value travels. A nullable function
//! field (`void Function()?`) and one named through a `typedef` get it too.
//! The row is left off
//! when a parameter of the field's function type is itself a function or a
//! type parameter of the class (which a construction may instantiate with a
//! function): Osprey writes no row on a parameter's function type, so a stored
//! function that calls that parameter could never be proven to fit `![]`.
use super::ast::{DartField, DartType};
use super::lower::Lowerer;
use crate::Parsed;
use osprey_ast::{EffectRef, Stmt, TypeField};

impl Lowerer<'_> {
    /// The record fields of a class's instance fields, with their rows.
    pub(super) fn instance_type_fields(
        &self,
        fields: &[DartField],
        type_params: &[String],
    ) -> Vec<TypeField> {
        fields
            .iter()
            .filter(|field| !field.is_static)
            .map(|field| TypeField {
                name: field.name.clone(),
                ty: field
                    .ty
                    .as_ref()
                    .map_or_else(|| "any".to_owned(), |ty| self.type_string(ty)),
                constraint: None,
                effects: field
                    .ty
                    .as_ref()
                    .is_some_and(|ty| self.closes_row(ty, type_params))
                    .then(Vec::new),
            })
            .collect()
    }
}

impl Lowerer<'_> {
    /// Whether a field of type `ty` gets the closed row `![]`: a function
    /// type, also behind `?` or a `typedef` without type parameters.
    fn closes_row(&self, ty: &DartType, type_params: &[String]) -> bool {
        match ty {
            DartType::Function { params, .. } => {
                !params.iter().any(|param| may_be_called(param, type_params))
            }
            DartType::Nullable(inner) => self.closes_row(inner, type_params),
            DartType::Named { name, args, .. } if args.is_empty() => self
                .project
                .and_then(|project| project.typedefs.get(name))
                .is_some_and(|(params, target)| {
                    params.is_empty() && self.closes_row(target, type_params)
                }),
            DartType::Named { .. } => false,
        }
    }
}

/// Whether a vtable method's signature can carry a closed effect row.
pub(super) fn method_closes_row(method: &super::ast::DartFn, type_params: &[String]) -> bool {
    !method.params.iter().any(|param| {
        param
            .ty
            .as_ref()
            .is_none_or(|ty| may_be_called(ty, type_params))
    })
}

/// Whether a parameter of this type may hold a function its callee calls.
fn may_be_called(ty: &DartType, type_params: &[String]) -> bool {
    match ty {
        DartType::Function { .. } => true,
        DartType::Nullable(inner) => may_be_called(inner, type_params),
        DartType::Named { name, args, .. } => args.is_empty() && type_params.contains(name),
    }
}

/// Whether [`populate_batch_effects`] will write rows: the batch declares a
/// Dart runtime effect (or `throws`) and has a closed function-typed field.
pub(super) fn will_populate(outputs: &[Parsed], throws: bool) -> bool {
    let mut effects = Vec::new();
    let mut closed = false;
    for output in outputs {
        collect_dart_runtime_effects(&output.program.statements, None, None, &mut effects);
        closed |= has_closed_row(&output.program.statements);
    }
    closed && (throws || !effects.is_empty())
}

fn has_closed_row(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Namespace { body, .. } => has_closed_row(body),
        Stmt::Module { body, .. } => body
            .iter()
            .any(|item| has_closed_row(std::slice::from_ref(&item.declaration))),
        Stmt::Type { variants, .. } => variants
            .iter()
            .flat_map(|variant| &variant.fields)
            .any(|field| field.effects.as_ref().is_some_and(Vec::is_empty)),
        _ => false,
    })
}

/// Give closed Dart function-typed record fields (`effects == Some([])`) the
/// batch's Dart runtime effects (`DartThrow`, `*_Store`, `*_Cell`, `*_State`,
/// `*_Effect`) and `Arith` when any exist in the batch, so a
/// stored function may perform them and a call through the field is still
/// tracked wherever the value travels. Pure batches stay `![]`.
pub(super) fn populate_batch_effects(outputs: &mut [Parsed], entry_namespace: Option<&str>) {
    let mut effects = Vec::new();
    for output in outputs.iter() {
        // A source that names no namespace lands in the project's default one.
        let statements = &output.program.statements;
        collect_dart_runtime_effects(statements, entry_namespace, None, &mut effects);
    }
    if effects.is_empty() {
        return;
    }
    effects.push(EffectRef {
        name: osprey_ast::ARITH_EFFECT.to_owned(),
        type_args: Vec::new(),
        position: None,
    });
    for output in outputs.iter_mut() {
        apply_batch_effects(&mut output.program.statements, &effects);
    }
}

/// Effects the Dart lowering declares itself, by exact name or by suffix.
const RUNTIME_EFFECTS: [&str; 2] = ["DartThrow", "Arith"];
/// `*_Widget` stays out: only `C_run` answers it, so a stored function that
/// reads `widget` is refused where it is stored ([FLAVOR-DART-STATE]).
const RUNTIME_EFFECT_SUFFIXES: [&str; 4] = ["_Store", "_Cell", "_State", "_Effect"];

fn is_dart_runtime_effect(name: &str) -> bool {
    !name.starts_with("__") && (RUNTIME_EFFECTS.contains(&name) || has_runtime_suffix(name))
}

/// Whether a private class's member `name` is exported all the same: its
/// storage effect, which a field row in another library names, and its scope
/// runner, which the entry's `main` runs under.
pub(super) fn is_exported_private(name: &str) -> bool {
    has_runtime_suffix(name) || name.ends_with(SCOPE_SUFFIX)
}

const SCOPE_SUFFIX: &str = "_scope";

/// Whether `name` is an effect a lowered Dart class declares for its storage.
fn has_runtime_suffix(name: &str) -> bool {
    RUNTIME_EFFECT_SUFFIXES.iter().any(|s| name.ends_with(s))
}

fn collect_dart_runtime_effects(
    stmts: &[Stmt],
    ns: Option<&str>,
    module: Option<&str>,
    out: &mut Vec<EffectRef>,
) {
    for stmt in stmts {
        collect_stmt_effects(stmt, ns, module, out);
    }
}

fn collect_stmt_effects(
    stmt: &Stmt,
    ns: Option<&str>,
    module: Option<&str>,
    out: &mut Vec<EffectRef>,
) {
    match stmt {
        Stmt::Namespace { name, body, .. } => {
            let label = name.label();
            collect_dart_runtime_effects(body, Some(label), module, out);
        }
        Stmt::Module { path, body, .. } => {
            let mod_name = path.segments.join("::");
            for item in body {
                collect_stmt_effects(&item.declaration, ns, Some(&mod_name), out);
            }
        }
        Stmt::Effect { name, .. } if is_dart_runtime_effect(name) => {
            let full = match (ns, module) {
                (Some(n), Some(m)) => format!("{n}::{m}::{name}"),
                (Some(n), None) => format!("{n}::{name}"),
                (None, Some(m)) => format!("{m}::{name}"),
                (None, None) => name.clone(),
            };
            if !out.iter().any(|e| e.name == full) {
                out.push(EffectRef {
                    name: full,
                    type_args: Vec::new(),
                    position: None,
                });
            }
        }
        _ => {}
    }
}

fn apply_batch_effects(stmts: &mut [Stmt], effects: &[EffectRef]) {
    for stmt in stmts {
        apply_stmt_effects(stmt, effects);
    }
}

fn apply_stmt_effects(stmt: &mut Stmt, effects: &[EffectRef]) {
    match stmt {
        Stmt::Namespace { body, .. } => apply_batch_effects(body, effects),
        Stmt::Module { body, .. } => {
            for item in body {
                apply_stmt_effects(&mut item.declaration, effects);
            }
        }
        Stmt::Type { variants, .. } => {
            for variant in variants {
                for field in &mut variant.fields {
                    if field.effects.as_ref().is_some_and(Vec::is_empty) {
                        field.effects = Some(effects.to_vec());
                    }
                }
            }
        }
        _ => {}
    }
}
