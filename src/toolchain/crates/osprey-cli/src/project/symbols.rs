//! The symbols of a project as JSON, each with the file and position it was written at.

use osprey_ast::Program;
use osprey_project::AssembledProject;

pub(super) fn project_symbols_json(
    json: String,
    project: &AssembledProject,
    program: &Program,
) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
        return json;
    };
    let symbols = osprey_lsp::analysis::collect_symbols(program);
    let Some(entries) = value.as_array_mut() else {
        return json;
    };
    for (entry, symbol) in entries.iter_mut().zip(&symbols) {
        update_project_symbol(entry, symbol, project);
    }
    serde_json::to_string(&value).unwrap_or(json)
}

fn update_project_symbol(
    entry: &mut serde_json::Value,
    symbol: &osprey_lsp::analysis::SymbolInfo,
    project: &AssembledProject,
) {
    restore_mangled_values(entry);
    let Some(object) = entry.as_object_mut() else {
        return;
    };
    if let Some(source_name) = project.source_name_by_mangled.get(&symbol.name) {
        drop(object.insert("name".to_string(), source_name.clone().into()));
    }
    let Some(position) = symbol.position else {
        return;
    };
    let Some((source, line)) = project.source_at_line(position.line) else {
        return;
    };
    drop(object.insert("line".to_string(), line.into()));
    drop(object.insert("path".to_string(), source.path.display().to_string().into()));
}

/// Show source names in every text of `value`, in one pass over each.
fn restore_mangled_values(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => {
            *text = osprey_ast::symbol::demangle_message(text).into_owned();
        }
        serde_json::Value::Array(values) => values.iter_mut().for_each(restore_mangled_values),
        serde_json::Value::Object(object) => object.values_mut().for_each(restore_mangled_values),
        serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => {}
    }
}
