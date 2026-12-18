//! Cross-item validation for the ML module surface. These checks need sibling
//! context but remain flavor-local, before canonical AST lowering.

use super::cst::MlItem;
use crate::SyntaxError;
use osprey_ast::Position;

pub(super) fn validate(items: &[MlItem], errors: &mut Vec<SyntaxError>) {
    let parsed_cleanly = errors.is_empty();
    validate_items(items, None, errors);
    // A syntax error can end a module early, so the export advice for the lines
    // after it would remove an `export` the code needs (#607).
    if !parsed_cleanly {
        errors.retain(|error| !EXPORT_CONTEXT.contains(&error.message.as_str()));
    }
}

/// The advice that an `export` is not needed where it stands.
const EXPORT_CONTEXT: [&str; 2] = [
    "Namespace declarations are already public, so `export` is not needed here. Remove it.",
    "A module with a signature exports exactly that signature, so `export` is not needed here. Remove it.",
];

fn validate_items(items: &[MlItem], module_ascribed: Option<bool>, errors: &mut Vec<SyntaxError>) {
    for (index, item) in items.iter().enumerate() {
        match item {
            MlItem::Namespace {
                body: Some(body), ..
            } => validate_items(body, None, errors),
            MlItem::Module {
                signature, body, ..
            } => validate_items(body, Some(signature.is_some()), errors),
            MlItem::Export {
                item: exported,
                pos,
            } => validate_export(items, index, exported, *pos, module_ascribed, errors),
            MlItem::Opaque { pos, .. } => push_error(
                errors,
                *pos,
                "An opaque representation needs exactly one `export opaque type` declaration. Keep only one.",
            ),
            MlItem::ValueSignature(sig) => {
                validate_signature_follower(items, index, &sig.name, false, sig.position, errors);
            }
            _ => {}
        }
    }
}

fn validate_export(
    items: &[MlItem],
    index: usize,
    exported: &MlItem,
    pos: Position,
    module_ascribed: Option<bool>,
    errors: &mut Vec<SyntaxError>,
) {
    validate_export_context(module_ascribed, pos, errors);
    if matches!(exported, MlItem::Binding { mutable: true, .. }) {
        push_error(errors, pos, "A mutable cell cannot be exported. Export a function that reads or changes it instead.");
    }
    if let MlItem::ValueSignature(sig) = exported {
        validate_signature_follower(items, index, &sig.name, true, pos, errors);
    }
    if let MlItem::Opaque { item, .. } = exported
        && !matches!(item.as_ref(), MlItem::Type { .. })
    {
        push_error(
            errors,
            pos,
            "'opaque' may modify only an exported type declaration",
        );
    }
}

fn validate_export_context(
    module_ascribed: Option<bool>,
    pos: Position,
    errors: &mut Vec<SyntaxError>,
) {
    match module_ascribed {
        None => push_error(errors, pos, EXPORT_CONTEXT[0]),
        Some(true) => push_error(errors, pos, EXPORT_CONTEXT[1]),
        Some(false) => {}
    }
}

fn validate_signature_follower(
    items: &[MlItem],
    index: usize,
    name: &str,
    exported_signature: bool,
    pos: Position,
    errors: &mut Vec<SyntaxError>,
) {
    let follower = items.get(index.saturating_add(1));
    if is_matching_bare(follower, name) {
        return;
    }
    let message = signature_error(follower, name, exported_signature);
    push_error(errors, pos, message);
}

fn is_matching_bare(follower: Option<&MlItem>, name: &str) -> bool {
    matches!(
        follower,
        Some(MlItem::Binding {
            name: following,
            ..
        }) if following == name
    )
}

fn signature_error(follower: Option<&MlItem>, name: &str, exported: bool) -> String {
    let double = matches!(
        follower,
        Some(MlItem::Export { item, .. })
            if matches!(item.as_ref(), MlItem::Binding { name: following, .. } if following == name)
    );
    if exported && double {
        format!(
            "'{name}' is already exported by its signature; remove 'export' from the definition"
        )
    } else {
        format!("signature for '{name}' must be immediately followed by its bare definition")
    }
}

fn push_error(errors: &mut Vec<SyntaxError>, position: Position, message: impl Into<String>) {
    errors.push(SyntaxError {
        message: message.into(),
        position,
    });
}

pub(super) fn is_exportable(item: &MlItem) -> bool {
    matches!(
        item,
        MlItem::Binding { .. }
            | MlItem::ValueSignature(_)
            | MlItem::Type { .. }
            | MlItem::Effect { .. }
            | MlItem::Extern { .. }
            | MlItem::Module { .. }
            | MlItem::Opaque { .. }
    )
}
