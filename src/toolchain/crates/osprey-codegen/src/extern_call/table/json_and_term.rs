//! The rows of the JSON handles, the JSON codec, the UTF-16 counts and the terminal.
use super::{row, Row, STR};
use crate::extern_call::table::{Ret, I64};
use crate::llty::LType;

/// JSON handles and codec (`json_*.c`), and the UTF-16 counts (`string_utf16.c`).
pub(super) const JSON: &[Row] = &[
    // --- UTF-16 counts of the Dart flavor (string_utf16.c) [FLAVOR-DART-STRINGS] ---
    row(
        "__utf16Length",
        "osp_string_utf16_length",
        &[STR, I64],
        Ret::Int,
    ),
    row(
        "__utf16Offset",
        "osp_string_utf16_offset",
        &[STR, I64],
        Ret::Int,
    ),
    row(
        "__utf16Substring",
        "osp_string_utf16_substring",
        &[STR, I64, I64],
        Ret::ResultStr(Some("substring: index out of range")),
    ),
    // --- JSON document handles (json_runtime.c) ---
    row("jsonParse", "json_parse", &[STR], Ret::ResultInt(None)),
    row("jsonGet", "json_get", &[I64, STR], Ret::ResultStr(None)),
    row(
        "jsonLength",
        "json_length",
        &[I64, STR],
        Ret::ResultInt(None),
    ),
    row("jsonFree", "json_free", &[I64], Ret::ResultInt(None)),
    // --- Json prelude primitives (json_codec.c) [BUILTIN-JSON-TYPED] ---
    row(
        "__jsonDecodeOpen",
        "json_decode_open",
        &[STR],
        Ret::ResultInt(None),
    ),
    row(
        "__jsonDecodePythonOpen",
        "json_decode_python_open",
        &[STR],
        Ret::ResultInt(None),
    ),
    row(
        "__jsonDecodeClose",
        "json_decode_close",
        &[I64],
        Ret::ResultInt(None),
    ),
    row("__jsonNodeKind", "json_node_kind", &[I64, I64], Ret::Int),
    row("__jsonNodeFirst", "json_node_first", &[I64, I64], Ret::Int),
    row("__jsonNodeEnd", "json_node_end", &[I64, I64], Ret::Int),
    row("__jsonNodeKey", "json_node_key", &[I64, I64], Ret::Str),
    row("__jsonNodeText", "json_node_text", &[I64, I64], Ret::Str),
    row("__jsonNodeInt", "json_node_int", &[I64, I64], Ret::Int),
    row(
        "__jsonNodeFloat",
        "json_node_float",
        &[I64, I64],
        Ret::Float,
    ),
    row(
        "__jsonWriterOpen",
        "json_writer_open",
        &[],
        Ret::ResultInt(None),
    ),
    row(
        "__jsonWriteRaw",
        "json_write_raw",
        &[I64, STR],
        Ret::StatusUnit,
    ),
    row(
        "__jsonWriteString",
        "json_write_string",
        &[I64, STR],
        Ret::StatusUnit,
    ),
    row(
        "__jsonWriteInt",
        "json_write_int",
        &[I64, I64],
        Ret::StatusUnit,
    ),
    row(
        "__jsonWriteFloat",
        "json_write_float",
        &[I64, LType::F64],
        Ret::StatusUnit,
    ),
    row(
        "__jsonWriterClose",
        "json_writer_close",
        &[I64],
        Ret::ResultStr(None),
    ),
];

/// Terminal control (`term_runtime.c`) [BUILTIN-TERM].
pub(super) const TERMINAL: &[Row] = &[
    row(
        "termRawMode",
        "term_raw_mode",
        &[I64],
        Ret::ResultUnit(None),
    ),
    row("termCols", "term_cols", &[], Ret::ResultInt(None)),
    row("termRows", "term_rows", &[], Ret::ResultInt(None)),
    row(
        "termReadKey",
        "term_read_key",
        &[],
        Ret::ResultStr(Some("termReadKey: the input has ended")),
    ),
    row("termClear", "term_clear", &[], Ret::ResultInt(None)),
    row(
        "termMoveCursor",
        "term_move_cursor",
        &[I64, I64],
        Ret::ResultInt(None),
    ),
    row(
        "termHideCursor",
        "term_hide_cursor",
        &[],
        Ret::ResultInt(None),
    ),
    row(
        "termShowCursor",
        "term_show_cursor",
        &[],
        Ret::ResultInt(None),
    ),
];
