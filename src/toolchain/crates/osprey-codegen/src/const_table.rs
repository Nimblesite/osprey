//! File-scope lists of known integers, read as tables [BUILTIN-LIST-CONSTANT].
//!
//! A function that reads such a list by name knows its length and its words
//! while compiling. Reading an element is then one bounds test and one load from
//! the program's own read-only data, with no list handle, cursor or call. The
//! words take the narrowest width that holds them all, so a table of small
//! numbers stays small in the cache.

use crate::builder::Codegen;
use crate::llty::{LType, Value};
use osprey_ast::Expr;

/// An empty list has no type that a table could show.
const FEWEST: usize = 1;

/// One such list.
#[derive(Clone)]
pub(crate) struct ConstTable {
    symbol: String,
    pub(crate) count: usize,
    width: &'static str,
}

/// Remember the file-scope binding `name` when `value` is a long enough list
/// of integer literals. Its data is written once some function reads it.
pub(crate) fn note(cg: &mut Codegen, name: &str, value: &Expr) {
    let Expr::List(items, _) = value else {
        return;
    };
    let words: Option<Vec<i64>> = items
        .iter()
        .map(|item| match item {
            Expr::Integer(word) => Some(*word),
            _ => None,
        })
        .collect();
    if let Some(words) = words.filter(|words| words.len() >= FEWEST) {
        drop(cg.const_words.insert(name.to_owned(), words));
    }
}

/// The table `list` names, when it names one that no local shadows.
pub(crate) fn of(cg: &mut Codegen, list: &Expr) -> Option<ConstTable> {
    let Expr::Identifier(name) = list else {
        return None;
    };
    if cg.lookup(name).is_some() || cg.cell_slots.contains_key(name) {
        return None;
    }
    if let Some(table) = cg.const_tables.get(name) {
        return Some(table.clone());
    }
    let words = cg.const_words.remove(name)?;
    let table = ConstTable {
        symbol: format!("osp.t.{name}"),
        count: words.len(),
        width: width_of(&words),
    };
    let listed: Vec<String> = words
        .iter()
        .map(|word| format!("{} {word}", table.width))
        .collect();
    cg.add_global(format!(
        "@{} = private unnamed_addr constant [{} x {}] [{}], align 8",
        table.symbol,
        table.count,
        table.width,
        listed.join(", ")
    ));
    drop(cg.const_tables.insert(name.clone(), table.clone()));
    Some(table)
}

/// The narrowest signed LLVM integer that holds every one of `words`.
fn width_of(words: &[i64]) -> &'static str {
    if words.iter().all(|word| i8::try_from(*word).is_ok()) {
        "i8"
    } else if words.iter().all(|word| i16::try_from(*word).is_ok()) {
        "i16"
    } else if words.iter().all(|word| i32::try_from(*word).is_ok()) {
        "i32"
    } else {
        "i64"
    }
}

impl ConstTable {
    /// Whether the table has an element at `index`. A negative index is, as an
    /// unsigned number, past the end of every table.
    pub(crate) fn has(&self, cg: &mut Codegen, index: &str) -> String {
        cg.emit_reg(format!("icmp ult i64 {index}, {}", self.count))
    }

    /// The element at `index`, which the table has.
    pub(crate) fn word(&self, cg: &mut Codegen, index: &str) -> Value {
        let Self {
            symbol,
            count,
            width,
        } = self;
        let array = format!("[{count} x {width}]");
        let at = cg.emit_reg(format!(
            "getelementptr inbounds {array}, {array}* @{symbol}, i64 0, i64 {index}"
        ));
        let word = cg.emit_reg(format!("load {width}, {width}* {at}"));
        if *width == "i64" {
            return Value::new(word, LType::I64);
        }
        Value::new(
            cg.emit_reg(format!("sext {width} {word} to i64")),
            LType::I64,
        )
    }
}
