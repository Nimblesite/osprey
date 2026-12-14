//! Shared abort ABI constants and layout contract with
//! `src/toolchain/compiler/runtime/abort_ctx.h` (#575 MS6) [ERR-MODEL-SEVEN].

pub(crate) const ABORT_CTX_TY: &str = "{ i64, i64, i64, i64, i64, void (i8*)*, i8* }";
pub(crate) const ABORT_HANDLER_TY: &str = "{ i8*, i32, i32, i64, i64 }";

pub(crate) const ABORT_NONE: u64 = 0;
pub(crate) const ABORT_DEADLINE: u64 = 1;
pub(crate) const ABORT_ARITH_TAG: u64 = 2;
pub(crate) const ABORT_HANDLER_BASE: u64 = 3;

pub(crate) const ARITH_KIND_OVERFLOW: i64 = 0;
pub(crate) const ARITH_KIND_DIVIDE_BY_ZERO: i64 = 1;
pub(crate) const ARITH_KIND_REMAINDER_BY_ZERO: i64 = 2;

pub(crate) fn arith_kind_tag(operation: &str) -> crate::error::Result<i64> {
    match operation {
        "overflow" => Ok(ARITH_KIND_OVERFLOW),
        "divideByZero" => Ok(ARITH_KIND_DIVIDE_BY_ZERO),
        "remainderByZero" => Ok(ARITH_KIND_REMAINDER_BY_ZERO),
        _ => Err(crate::error::CodegenError::invalid(
            "unknown arithmetic fault",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const HEADER: &str = include_str!("../../../../../compiler/runtime/abort_ctx.h");

    fn parse_defines(source: &str) -> BTreeMap<String, i64> {
        let mut found = BTreeMap::new();
        for line in source.lines() {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("#define ") else {
                continue;
            };
            let mut parts = rest.split_whitespace();
            let (Some(name), Some(raw)) = (parts.next(), parts.next()) else {
                continue;
            };
            if !name.starts_with("OSP_ABORT_") && !name.starts_with("OSP_ARITH_KIND_") {
                continue;
            }
            let digits = raw.trim_end_matches(['U', 'L', 'u', 'l']);
            let value = digits
                .parse::<i64>()
                .unwrap_or_else(|err| panic!("invalid numeric define {name}={raw}: {err}"));
            let _ = found.insert(name.to_owned(), value);
        }
        found
    }

    fn parse_struct_fields(source: &str, name: &str) -> Vec<String> {
        let header = format!("typedef struct {name} {{");
        let after = source
            .split_once(&header)
            .unwrap_or_else(|| panic!("missing `{header}` in abort_ctx.h"))
            .1;
        let body = after
            .split_once('}')
            .unwrap_or_else(|| panic!("unterminated struct `{name}` in abort_ctx.h"))
            .0;
        body.lines()
            .filter_map(|line| {
                let code = line.split("//").next()?.trim();
                code.strip_suffix(';').map(str::to_owned)
            })
            .collect()
    }

    fn verify_header(source: &str) -> Result<(), String> {
        let expected: BTreeMap<String, i64> = [
            ("OSP_ABORT_NONE", i64::try_from(ABORT_NONE).unwrap_or(-1)),
            (
                "OSP_ABORT_DEADLINE",
                i64::try_from(ABORT_DEADLINE).unwrap_or(-1),
            ),
            (
                "OSP_ABORT_ARITH_TAG",
                i64::try_from(ABORT_ARITH_TAG).unwrap_or(-1),
            ),
            (
                "OSP_ABORT_HANDLER_BASE",
                i64::try_from(ABORT_HANDLER_BASE).unwrap_or(-1),
            ),
            ("OSP_ARITH_KIND_OVERFLOW", ARITH_KIND_OVERFLOW),
            ("OSP_ARITH_KIND_DIVIDE_BY_ZERO", ARITH_KIND_DIVIDE_BY_ZERO),
            (
                "OSP_ARITH_KIND_REMAINDER_BY_ZERO",
                ARITH_KIND_REMAINDER_BY_ZERO,
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let actual = parse_defines(source);
        if actual != expected {
            return Err(format!(
                "abort_ctx.h macros drifted: expected {expected:?}, got {actual:?}"
            ));
        }
        let ctx_fields = parse_struct_fields(source, "OspAbortCtx");
        let ctx_llvm_count = ABORT_CTX_TY.split(',').count();
        if ctx_fields.len() != ctx_llvm_count {
            return Err(format!(
                "OspAbortCtx field count {} != ABORT_CTX_TY {}",
                ctx_fields.len(),
                ctx_llvm_count
            ));
        }
        let handler_fields = parse_struct_fields(source, "OspAbortHandler");
        let handler_llvm_count = ABORT_HANDLER_TY.split(',').count();
        if handler_fields.len() != handler_llvm_count {
            return Err(format!(
                "OspAbortHandler field count {} != ABORT_HANDLER_TY {}",
                handler_fields.len(),
                handler_llvm_count
            ));
        }
        Ok(())
    }

    #[test]
    fn abort_abi_constants_and_structs_match_c_runtime_header() {
        assert_eq!(verify_header(HEADER), Ok(()));
    }

    #[test]
    fn abort_abi_contract_rejects_drifted_macros_or_layouts() {
        let drifted_value =
            HEADER.replace("OSP_ABORT_DEADLINE     1ULL", "OSP_ABORT_DEADLINE     9ULL");
        assert!(verify_header(&drifted_value).is_err());
        let extra_macro = format!("{HEADER}\n#define OSP_ABORT_EXTRA 99ULL\n");
        assert!(verify_header(&extra_macro).is_err());
        let dropped_field = HEADER.replace("    OspAbortHandler *handlers;\n", "");
        assert!(verify_header(&dropped_field).is_err());
    }
}
