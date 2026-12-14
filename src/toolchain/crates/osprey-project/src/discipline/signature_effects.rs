//! The exported effects of a module in its rendered export signature
//! ([TYPES-DISCIPLINE-BOUNDARY]). A signature item for an effect is written
//! exactly as the ML declaration is, so an ML source lends its own lines: the
//! effect's head without `export`, then one line per operation. A module of
//! another flavor still lists its effects as left out.

use super::imports::exported_items;
use crate::SourceFile;
use osprey_ast::{Position, Stmt};
use osprey_syntax::Flavor;

/// The keyword an exported declaration opens with.
const EXPORT: &str = "export ";

/// Whether the signature of `source` renders its exported effects.
pub(super) const fn rendered(source: &SourceFile) -> bool {
    matches!(source.flavor, Flavor::Ml)
}

/// The signature items of every exported effect of module `module`.
pub(super) fn items(source: &SourceFile, module: &str) -> String {
    if !rendered(source) {
        return String::new();
    }
    let lines: Vec<&str> = source.source.lines().collect();
    exported_items(source, module)
        .filter_map(|declaration| item(&lines, declaration))
        .collect()
}

/// One effect as its signature item, or nothing when a line of it has no
/// position to read: the ascription then reports the missing effect.
fn item(lines: &[&str], declaration: &Stmt) -> Option<String> {
    let Stmt::Effect {
        operations,
        position,
        ..
    } = declaration
    else {
        return None;
    };
    let head = written(lines, *position)?;
    let head = head.strip_prefix(EXPORT).unwrap_or(head);
    let operations = operations
        .iter()
        .map(|operation| written(lines, operation.position).map(|line| format!("        {line}\n")))
        .collect::<Option<String>>()?;
    Some(format!("    {head}\n{operations}"))
}

/// The source line `position` stands on, without its indentation.
fn written<'a>(lines: &[&'a str], position: Option<Position>) -> Option<&'a str> {
    let line = usize::try_from(position?.line).ok()?.checked_sub(1)?;
    lines.get(line).map(|text| text.trim())
}
