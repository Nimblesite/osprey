//! Content-addressed on-disk cache for redundant-annotation and callback
//! warning proofs ([ANALYZER-PERF-CACHE], #467).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use osprey_ast::Position;
use osprey_types::TypeWarning;

use crate::executable_cache::{directory_is_safe, hash_file_identity};
use crate::project::CompilationInput;

/// Optional override for the warning-proof cache directory.
pub(crate) const WARNING_CACHE_DIR_ENV: &str = "OSPREY_WARNING_CACHE_DIR";

/// Return cached analysed warnings for `input`, or compute and store them
/// atomically under the cache directory when available.
pub(crate) fn load_or_compute(
    input: &CompilationInput,
    foreign: &[(u32, u32)],
    compute: impl FnOnce() -> Vec<TypeWarning>,
) -> Vec<TypeWarning> {
    let Some(dir) = cache_directory() else {
        return compute();
    };
    load_or_compute_in(&dir, input, foreign, compute)
}

fn load_or_compute_in(
    dir: &Path,
    input: &CompilationInput,
    foreign: &[(u32, u32)],
    compute: impl FnOnce() -> Vec<TypeWarning>,
) -> Vec<TypeWarning> {
    let key = cache_key(input, foreign);
    let path = dir.join(format!("warnings-{key:016x}.json"));
    if let Some(hit) = read_entry(&path) {
        return hit;
    }
    let warnings = compute();
    write_entry(&path, &warnings);
    warnings
}

fn cache_directory() -> Option<PathBuf> {
    let dir = match std::env::var_os(WARNING_CACHE_DIR_ENV) {
        Some(value) if value.is_empty() => return None,
        Some(value) => PathBuf::from(value),
        None => {
            let target = Path::new("target");
            if !target.is_dir() {
                return None;
            }
            target.join("osprey-cache").join("warnings")
        }
    };
    if std::fs::create_dir_all(&dir).is_err() || !directory_is_safe(&dir) {
        return None;
    }
    Some(dir)
}

fn cache_key(input: &CompilationInput, foreign: &[(u32, u32)]) -> u64 {
    let mut state = DefaultHasher::new();
    "osprey-warning-cache-v1".hash(&mut state);
    env!("CARGO_PKG_VERSION").hash(&mut state);
    hash_file_identity(std::env::current_exe().ok().as_deref(), &mut state);
    input.source().hash(&mut state);
    input.display_path().hash(&mut state);
    input.public_api().hash(&mut state);
    foreign.hash(&mut state);
    state.finish()
}

fn read_entry(path: &Path) -> Option<Vec<TypeWarning>> {
    let text = std::fs::read_to_string(path).ok()?;
    let items = serde_json::from_str::<Vec<serde_json::Value>>(&text).ok()?;
    items.iter().map(decode_warning).collect()
}

fn write_entry(path: &Path, warnings: &[TypeWarning]) {
    let payload: Vec<serde_json::Value> = warnings.iter().map(encode_warning).collect();
    let Ok(text) = serde_json::to_string(&payload) else {
        return;
    };
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_err() {
        drop(std::fs::remove_file(&tmp));
    }
}

fn encode_warning(warning: &TypeWarning) -> serde_json::Value {
    let (line, col) =
        warning
            .position
            .map_or((serde_json::Value::Null, serde_json::Value::Null), |pos| {
                (
                    serde_json::Value::from(pos.line),
                    serde_json::Value::from(pos.column),
                )
            });
    serde_json::Value::Array(vec![
        serde_json::Value::from(warning.rule),
        serde_json::Value::from(warning.message.as_str()),
        line,
        col,
    ])
}

fn decode_warning(value: &serde_json::Value) -> Option<TypeWarning> {
    let items = value.as_array()?;
    let rule = static_rule(items.first()?.as_str()?)?;
    let message = items.get(1)?.as_str()?.to_owned();
    let position = match (items.get(2)?.as_u64(), items.get(3)?.as_u64()) {
        (Some(line), Some(column)) => Some(Position {
            line: u32::try_from(line).ok()?,
            column: u32::try_from(column).ok()?,
        }),
        (None, None) => None,
        _ => return None,
    };
    Some(TypeWarning {
        message,
        position,
        rule,
    })
}

fn static_rule(name: &str) -> Option<&'static str> {
    osprey_types::LINT_RULES
        .iter()
        .copied()
        .find(|rule| *rule == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_disk_cache_hit_skip_recomputation() -> Result<(), String> {
        let dir =
            std::env::temp_dir().join(format!("osprey-warning-cache-test-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let source = "fn f(x: int) -> int = x\n";
        let parsed = osprey_syntax::parse_program(source);
        let input = CompilationInput::script("cache_test.osp", source.to_owned(), parsed.program);
        let expected = vec![TypeWarning {
            message: "test message".to_owned(),
            position: Some(Position { line: 1, column: 6 }),
            rule: osprey_types::REDUNDANT_ANNOTATION,
        }];
        let mut calls = 0usize;
        let first = load_or_compute_in(&dir, &input, &[], || {
            calls += 1;
            expected.clone()
        });
        let second = load_or_compute_in(&dir, &input, &[], || {
            calls += 1;
            Vec::new()
        });
        assert_eq!(calls, 1, "second lookup must hit cache without recomputing");
        assert_eq!(first, expected);
        assert_eq!(second, expected);
        let edited_source = "fn f(x: int) -> int = x + 1\n";
        let edited = CompilationInput::script(
            "cache_test.osp",
            edited_source.to_owned(),
            osprey_syntax::parse_program(edited_source).program,
        );
        let third = load_or_compute_in(&dir, &edited, &[], || {
            calls += 1;
            Vec::new()
        });
        assert_eq!(calls, 2, "edited source must miss cache and recompute");
        assert_eq!(third, []);
        drop(std::fs::remove_dir_all(&dir));
        Ok(())
    }
}
