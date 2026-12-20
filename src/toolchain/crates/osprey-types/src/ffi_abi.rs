//! Shared FFI C-struct classification and validation ([FFI-STRUCT-VALUE]).
//!
//! Both the type checker and codegen read this module so there is one rule for
//! which records cross an `extern` boundary by value and which are rejected at
//! compile time (never silently lowered to `i8*`).

#[path = "ffi_memory.rs"]
pub mod memory;

use crate::numeric::Numeric;
use crate::ty::{names, Type};

/// One C-compatible field inside an FFI value record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FfiFieldKind {
    /// Fixed-width numeric scalar from [`Numeric`].
    Numeric(Numeric),
    /// C `_Bool` (1-byte `i8` storage inside a C struct).
    Bool,
    /// Opaque C pointer (`void *` / `i8*`).
    Ptr,
    /// Nested non-generic, acyclic FFI value record.
    Record(String),
}

/// Why a record cannot cross an `extern` signature by value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FfiRecordError {
    /// A generic record (`Box<int>`) has no fixed C layout.
    Generic(String),
    /// An opaque record hides its layout across module boundaries.
    Opaque(String),
    /// C forbids zero-sized structs.
    Empty(String),
    /// A recursive record has infinite C struct size.
    Recursive(String),
    /// A field type has no C value representation.
    InvalidField {
        /// Owning record name.
        record: String,
        /// Field name inside `record`.
        field: String,
        /// Rendered Osprey type of the offending field.
        field_type: String,
    },
}

/// Minimal record metadata shared by `Checker` and `ProgramTypes`.
#[derive(Clone, Debug)]
pub struct RecordDescriptor {
    /// Whether this type has declared type parameters.
    pub is_generic: bool,
    /// Whether this type is opaque outside its defining module.
    pub is_opaque: bool,
    /// Ordered `(field_name, field_type)` pairs.
    pub fields: Vec<(String, Type)>,
}

/// Classify a named record for C struct-by-value FFI, validating nested records
/// and rejecting cycles, generics, opaque records, empty records, and non-FFI
/// fields.
///
/// Returns `Ok(None)` when `name` is not a declared record, `Ok(Some(fields))`
/// when it is a valid C-layout record, and `Err(reason)` when it is a record
/// that cannot cross C FFI by value.
///
/// # Errors
/// Returns [`FfiRecordError`] when `name` is a declared record that cannot be
/// laid out as a C value struct.
pub(crate) fn classify_ffi_record<F>(
    name: &str,
    lookup: &F,
) -> Result<Option<Vec<(String, FfiFieldKind)>>, FfiRecordError>
where
    F: Fn(&str) -> Option<RecordDescriptor>,
{
    let mut visiting = Vec::new();
    classify_inner(name, lookup, &mut visiting)
}

fn classify_inner<F>(
    name: &str,
    lookup: &F,
    visiting: &mut Vec<String>,
) -> Result<Option<Vec<(String, FfiFieldKind)>>, FfiRecordError>
where
    F: Fn(&str) -> Option<RecordDescriptor>,
{
    let Some(desc) = lookup(name) else {
        return Ok(None);
    };
    check_record_header(name, &desc, visiting)?;
    visiting.push(name.to_owned());
    let mut out = Vec::with_capacity(desc.fields.len());
    for (field, ty) in &desc.fields {
        out.push((
            field.clone(),
            classify_field(name, field, ty, lookup, visiting)?,
        ));
    }
    drop(visiting.pop());
    Ok(Some(out))
}

fn check_record_header(
    name: &str,
    desc: &RecordDescriptor,
    visiting: &[String],
) -> Result<(), FfiRecordError> {
    if desc.is_opaque {
        return Err(FfiRecordError::Opaque(name.to_owned()));
    }
    if desc.is_generic {
        return Err(FfiRecordError::Generic(name.to_owned()));
    }
    if desc.fields.is_empty() {
        return Err(FfiRecordError::Empty(name.to_owned()));
    }
    if visiting.iter().any(|seen| seen == name) {
        return Err(FfiRecordError::Recursive(name.to_owned()));
    }
    Ok(())
}

fn classify_field<F>(
    owner: &str,
    field: &str,
    ty: &Type,
    lookup: &F,
    visiting: &mut Vec<String>,
) -> Result<FfiFieldKind, FfiRecordError>
where
    F: Fn(&str) -> Option<RecordDescriptor>,
{
    if let Some(num) = Numeric::of_type(ty) {
        return Ok(FfiFieldKind::Numeric(num));
    }
    if ty.is_named(names::BOOL) {
        return Ok(FfiFieldKind::Bool);
    }
    if ty.is_named(names::PTR) {
        return Ok(FfiFieldKind::Ptr);
    }
    if let Type::Con { name, args } = ty
        && let Some(sub) = lookup(name)
    {
        if !args.is_empty() || sub.is_generic {
            return Err(FfiRecordError::Generic(ty.to_string()));
        }
        drop(classify_inner(name, lookup, visiting)?);
        return Ok(FfiFieldKind::Record(name.clone()));
    }
    Err(FfiRecordError::InvalidField {
        record: owner.to_owned(),
        field: field.to_owned(),
        field_type: ty.to_string(),
    })
}

/// Format a plain-English diagnostic when an `extern` signature names a type
/// that cannot safely cross the C ABI ([FFI-STRUCT-VALUE]).
pub(crate) fn extern_type_error<F, U>(
    extern_name: &str,
    ty: &Type,
    in_callback: bool,
    lookup_record: &F,
    is_user_union: &U,
) -> Option<String>
where
    F: Fn(&str) -> Option<RecordDescriptor>,
    U: Fn(&str) -> bool,
{
    match ty {
        Type::Record { .. } => Some(format!(
            "Extern `{extern_name}` cannot pass or return anonymous record `{ty}` by value. Declare a named record with C-compatible fields (fixed-width numbers, `bool`, `Ptr`, or C-layout records), or pass `Ptr`."
        )),
        Type::Fun { params, ret } => params
            .iter()
            .chain(std::iter::once(ret.as_ref()))
            .find_map(|part| {
                extern_type_error(extern_name, part, true, lookup_record, is_user_union)
            }),
        Type::Con { name, args } => {
            extern_named_error(extern_name, ty, name, args, in_callback, lookup_record, is_user_union)
        }
        _ => None,
    }
}

fn extern_named_error<F, U>(
    extern_name: &str,
    ty: &Type,
    name: &str,
    args: &[Type],
    in_callback: bool,
    lookup_record: &F,
    is_user_union: &U,
) -> Option<String>
where
    F: Fn(&str) -> Option<RecordDescriptor>,
    U: Fn(&str) -> bool,
{
    if is_user_union(name) && name != names::RESULT {
        return Some(format!(
            "Extern `{extern_name}` cannot pass or return union `{ty}` by value because Osprey unions use a tagged heap layout. Pass `Ptr` or a flat C-layout record instead."
        ));
    }
    drop(lookup_record(name)?);
    if !args.is_empty() {
        return Some(record_error_message(
            extern_name,
            &FfiRecordError::Generic(ty.to_string()),
        ));
    }
    match classify_ffi_record(name, lookup_record) {
        Ok(Some(_)) if in_callback => Some(format!(
            "Extern callback in `{extern_name}` cannot pass or return record `{name}` by value. Pass a `Ptr` to the struct instead."
        )),
        Ok(_) => None,
        Err(err) => Some(record_error_message(extern_name, &err)),
    }
}

fn record_error_message(extern_name: &str, err: &FfiRecordError) -> String {
    match err {
        FfiRecordError::Generic(name) => format!(
            "Extern `{extern_name}` cannot pass or return generic record `{name}` by value. Declare a non-generic record with fixed C-compatible fields, or pass `Ptr`."
        ),
        FfiRecordError::Opaque(name) => format!(
            "Extern `{extern_name}` cannot pass or return opaque record `{name}` by value because its C layout is hidden. Pass `Ptr` or expose the record's fields."
        ),
        FfiRecordError::Empty(name) => format!(
            "Extern `{extern_name}` cannot pass or return empty record `{name}` by value because C has no zero-sized structs. Add a C-compatible field or pass `Ptr`."
        ),
        FfiRecordError::Recursive(name) => format!(
            "Extern `{extern_name}` cannot pass or return recursive record `{name}` by value because its C struct size is unbounded. Break the cycle with `Ptr`."
        ),
        FfiRecordError::InvalidField {
            record,
            field,
            field_type,
        } => format!(
            "Extern `{extern_name}` cannot pass or return record `{record}` by value because field `{field}` has type `{field_type}`, which is not a C value field. Use fixed-width numbers, `bool`, `Ptr`, or C-layout records, or pass `Ptr`."
        ),
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::{accepts, rejects_with};
    use osprey_syntax::Flavor;

    #[test]
    fn ffi_records_accept_scalars_bool_ptr_and_nested_records_in_any_order() {
        accepts(
            Flavor::Default,
            "extern fn ts_tree_root_node(tree: Ptr) -> TSNode\n\
             extern fn ts_node_end_byte(node: TSNode) -> uint32\n\
             extern fn ts_node_range(node: TSNode) -> TSRange\n\
             type TSPoint = { row: uint32, column: uint32 }\n\
             type TSNode = { c0: uint32, c1: uint32, c2: uint32, c3: uint32, id: Ptr, tree: Ptr }\n\
             type TSRange = { startPoint: TSPoint, endPoint: TSPoint, startByte: uint32, endByte: uint32 }\n\
             type AllScalars = { a: int8, b: int16, c: int32, d: int, e: uint8, f: uint16, g: uint32, h: float16, i: float32, j: float, k: bool, p: Ptr }\n\
             extern fn take_all(s: AllScalars) -> AllScalars\n",
        );
        accepts(
            Flavor::Ml,
            "type TSNode =\n    c0 : uint32\n    c1 : uint32\n    c2 : uint32\n    c3 : uint32\n    id : Ptr\n    tree : Ptr\n\
             extern ts_tree_root_node (tree : Ptr) -> TSNode\n\
             extern ts_node_end_byte (node : TSNode) -> uint32\n",
        );
    }

    #[test]
    fn non_ffi_records_and_unions_in_extern_are_rejected_with_clear_diagnostics() {
        let cases = [
            (
                "type BadStr = { name: string, count: int }\nextern fn f(x: BadStr) -> int\n",
                "field `name` has type `string`",
            ),
            (
                "type BadList = { items: List<int> }\nextern fn f(x: BadList) -> int\n",
                "field `items` has type `List<int>`",
            ),
            (
                "type BadFn = { cb: fn(int) -> int }\nextern fn f() -> BadFn\n",
                "field `cb` has type `(int) -> int`",
            ),
            (
                "type Box<T> = { value: T }\nextern fn f(x: Box<int>) -> int\n",
                "generic record `Box<int>`",
            ),
            (
                "type Cycle = { next: Cycle }\nextern fn f(x: Cycle) -> int\n",
                "recursive record `Cycle`",
            ),
            (
                "type A = { b: B }\ntype B = { a: A }\nextern fn f(x: A) -> int\n",
                "recursive record `A`",
            ),
            (
                "type Outer = { inner: BadInner }\ntype BadInner = { label: string }\nextern fn f(x: Outer) -> int\n",
                "field `label` has type `string`",
            ),
            (
                "type Shape = Circle { r: float } | Rect { w: float, h: float }\nextern fn area(s: Shape) -> float\n",
                "union `Shape`",
            ),
            (
                "extern fn takes_anon(x: { a: int, b: int }) -> int\n",
                "anonymous record",
            ),
            (
                "type Point = { x: int, y: int }\nextern fn register(cb: fn(Point) -> int) -> int\n",
                "Extern callback in `register` cannot pass or return record `Point` by value",
            ),
        ];
        for (src, needle) in cases {
            rejects_with(Flavor::Default, src, needle);
        }
    }
}
