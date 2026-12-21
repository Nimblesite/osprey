//! The exported effects of a module in its rendered export signature
//! ([TYPES-DISCIPLINE-BOUNDARY]). Rendered directly from the canonical AST
//! [`Stmt::Effect`], so every Osprey flavor (Default, ML, Python, TypeScript,
//! Dart) exports its effects identically without scraping source lines.

use super::imports::exported_items;
use crate::SourceFile;
use osprey_ast::{EffectOperation, Multiplicity, OperationMode, Stmt, TypeParam, Variance};

/// Whether `declaration` is an exported effect that renders into a signature.
pub(super) fn renders(declaration: &Stmt) -> bool {
    item(declaration).is_some()
}

/// The signature items of every exported effect of module `module`.
pub(super) fn items(source: &SourceFile, module: &str) -> String {
    exported_items(source, module).filter_map(item).collect()
}

/// Render one canonical [`Stmt::Effect`] as an ML signature item, or `None`
/// when it is not an effect or cannot be spelled in ML signature syntax.
fn item(declaration: &Stmt) -> Option<String> {
    let Stmt::Effect {
        name,
        type_params,
        operations,
        ..
    } = declaration
    else {
        return None;
    };
    if operations.is_empty() {
        return None;
    }
    let rendered_ops = operations
        .iter()
        .map(render_operation)
        .collect::<Option<String>>()?;
    let binders = render_type_params(type_params);
    Some(format!("    effect {name}{binders}\n{rendered_ops}"))
}

fn render_type_params(type_params: &[TypeParam]) -> String {
    type_params
        .iter()
        .map(|param| match param.variance {
            Variance::Covariant => format!(" out {}", param.name),
            Variance::Contravariant => format!(" in {}", param.name),
            Variance::Invariant => format!(" {}", param.name),
        })
        .collect()
}

fn render_operation(op: &EffectOperation) -> Option<String> {
    let (payload, ret) = split_fn_type(&op.ty)?;
    let control = if op.mode == OperationMode::Control {
        "control "
    } else {
        ""
    };
    let multiplicity = match op.declared_multiplicity {
        Some(Multiplicity::Abort) => "abort ",
        Some(Multiplicity::Once) => "once ",
        Some(Multiplicity::Many) => "many ",
        None => "",
    };
    let replayable = if op.replayable { "replayable " } else { "" };
    Some(format!(
        "        {control}{multiplicity}{replayable}{} : {payload} => {ret}\n",
        op.name
    ))
}

/// Split an operation's canonical `fn(params) -> ret` string into ML
/// `(payload, result)` spellings.
fn split_fn_type(ty: &str) -> Option<(String, String)> {
    let rest = ty.trim().strip_prefix("fn(")?;
    let close = matching_paren(rest)?;
    let raw_params = rest.get(..close)?.trim();
    let after = rest.get(close + 1..)?.trim();
    let raw_ret = after.strip_prefix("->")?.trim();
    if raw_ret.is_empty() {
        return None;
    }
    let payload = if raw_params.is_empty() {
        String::from("Unit")
    } else if has_top_level_comma(raw_params) {
        format!("({})", render_type_list(raw_params))
    } else {
        render_ml_type(raw_params)
    };
    Some((payload, render_ml_type(raw_ret)))
}

fn render_type_list(params: &str) -> String {
    split_top_level_commas(params)
        .into_iter()
        .map(|part| render_ml_type(part.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Convert nested `fn(A, B) -> R` spellings into ML `((A, B) -> R)`.
fn render_ml_type(ty: &str) -> String {
    let trimmed = ty.trim();
    if let Some((payload, ret)) = split_fn_type(trimmed) {
        return format!("({payload} -> {ret})");
    }
    trimmed.to_owned()
}

fn matching_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '<' | '[' => depth = depth.saturating_add(1),
            ')' if depth == 0 => return Some(idx),
            ')' | '>' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn has_top_level_comma(text: &str) -> bool {
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '(' | '<' | '[' => depth = depth.saturating_add(1),
            ')' | '>' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn split_top_level_commas(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '(' | '<' | '[' => depth = depth.saturating_add(1),
            ')' | '>' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                if let Some(slice) = text.get(start..idx) {
                    parts.push(slice);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if let Some(tail) = text.get(start..) {
        parts.push(tail);
    }
    parts
}
