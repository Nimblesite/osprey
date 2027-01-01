//! How each [`Report`] becomes the JSON result of its request.

use super::ENCODING;
use crate::model::Report;
use crate::wire;
use lspkit_server::{HandlerResult, JsonRpcError};
use serde_json::Value;

/// LSP `RequestFailed`: the request was valid but could not be answered.
const REQUEST_FAILED: i32 = -32803;

/// Why Format Document changed nothing, at the first line the formatter could
/// not read (`line:column: message`), so the editor can say so (#607).
pub(super) fn format_failed(errors: &[String]) -> HandlerResult {
    HandlerResult::Err(JsonRpcError::new(REQUEST_FAILED, format_failure(errors)))
}

/// The message: a line the author can fix, or the formatter's own refusal,
/// which no edit of theirs mends.
pub(super) fn format_failure(errors: &[String]) -> String {
    let first = errors.first().map_or("", String::as_str);
    match first.splitn(3, ':').collect::<Vec<_>>().as_slice() {
        [line, column, message] if line.parse::<u32>().is_ok() && column.parse::<u32>().is_ok() => {
            format!(
                "Format Document left this file unchanged: line {line}, column {column}:{}. Fix that line, then format again.",
                message.trim_end_matches('.')
            )
        }
        _ => format!(
            "Format Document left this file unchanged: {}.",
            first.trim_end_matches('.')
        ),
    }
}

pub(super) fn result(value: Value) -> HandlerResult {
    HandlerResult::Ok(value)
}

pub(super) fn empty_ok() -> HandlerResult {
    HandlerResult::Ok(Value::Null)
}

pub(super) fn hover_value(report: Option<Report>) -> Value {
    match report {
        Some(Report::Hover(markdown)) => wire::hover_result(markdown),
        _ => Value::Null,
    }
}

pub(super) fn locations_value(report: Option<Report>) -> Value {
    match report {
        Some(Report::Locations(locations)) => wire::locations_result(&locations),
        _ => Value::Array(Vec::new()),
    }
}

pub(super) fn signature_value(report: Option<Report>) -> Value {
    match report {
        Some(Report::Signature(info)) => wire::signature_result(info),
        _ => Value::Null,
    }
}

pub(super) fn symbols_value(report: Option<Report>, text: &str) -> Value {
    match report {
        Some(Report::Symbols(symbols)) => wire::symbols_result(&symbols, text, ENCODING),
        _ => Value::Array(Vec::new()),
    }
}

pub(super) fn completion_value(report: Option<Report>) -> Value {
    match report {
        Some(Report::Completion(items)) => wire::completion_result(&items),
        _ => wire::completion_result(&[]),
    }
}
