//! [PROOF-COVERAGE-IR] Emitted IR as `ir_lean --coverage` measures it. The
//! IR-to-Lean package is the authority on what it translates, how big each
//! function is and what Lean calls it; this module only reads its rows:
//! `IR-LEAN-COVERAGE <instructions> <translated 0|1> <symbol> <signature>`.

/// One function `ir_lean` read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// The symbol.
    pub name: String,
    /// Its instructions, as `ir_lean` counts them.
    pub lines: u64,
    /// Whether `ir_lean` translated its body.
    pub translated: bool,
    /// The names its Lean module gives it: the symbol, and the signature name
    /// when it has one.
    pub lean_names: Vec<String>,
}

/// The marker every coverage row starts with.
const ROW: &str = "IR-LEAN-COVERAGE";

/// Every function in `ir_lean --coverage` output.
///
/// # Errors
/// When the output holds `ir_lean`'s failure line or a malformed row.
pub fn definitions(rows: &str) -> Result<Vec<Definition>, String> {
    rows.lines()
        .filter(|line| !line.trim().is_empty())
        .map(row)
        .collect()
}

fn row(line: &str) -> Result<Definition, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let malformed = || format!("not an {ROW} row: {line}");
    let [marker, count, done, name, signature] = fields.as_slice() else {
        return Err(malformed());
    };
    if *marker != ROW || name.is_empty() {
        return Err(malformed());
    }
    let lines = count
        .parse::<u64>()
        .map_err(|e| format!("{}: {e}", malformed()))?;
    let translated = match *done {
        "1" => true,
        "0" => false,
        _ => return Err(malformed()),
    };
    let mut lean_names = vec![(*name).to_owned()];
    lean_names.extend((!signature.is_empty()).then(|| (*signature).to_owned()));
    Ok(Definition {
        name: (*name).to_owned(),
        lines,
        translated,
        lean_names,
    })
}
