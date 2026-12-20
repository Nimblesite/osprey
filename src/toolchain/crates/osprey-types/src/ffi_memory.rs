//! Typed native memory declarations [FFI-CHECKED-MEMORY].
//! The suffix distinguishes declarations. Types come only from the signature.
use super::{classify_field, FfiFieldKind, RecordDescriptor};
use crate::ty::{names, Type};

/// The native operation an extern declaration requests.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Access {
    /// Allocate a caller-owned array filled with the initial value.
    New,
    /// Read one element from an allocation with a known extent.
    Read,
    /// Copy one element of a live foreign array with a stated extent.
    Borrow,
    /// Replace one element of a caller-owned allocation.
    Write,
}

impl Access {
    fn parse(name: &str) -> Option<Self> {
        let (op, suffix) = name.strip_prefix("osprey_ffi_")?.split_once('_')?;
        if suffix.is_empty() {
            return None;
        }
        match op {
            "new" => Some(Self::New),
            "read" => Some(Self::Read),
            "borrow" => Some(Self::Borrow),
            "write" => Some(Self::Write),
            _ => None,
        }
    }

    fn expected(self) -> &'static str {
        match self {
            Self::New => "(int, T) -> Ptr",
            Self::Read => "(Ptr, int) -> Result<T, string>",
            Self::Borrow => "(Ptr, int, int) -> Result<T, string>",
            Self::Write => "(Ptr, int, T) -> bool",
        }
    }

    fn element<'a>(self, params: &'a [Type], ret: &'a Type) -> Option<&'a Type> {
        match (self, params) {
            (Self::New, [n, t]) if n.is_named(names::INT) && ret.is_named(names::PTR) => Some(t),
            (Self::Write, [p, i, t])
                if p.is_named(names::PTR)
                    && i.is_named(names::INT)
                    && ret.is_named(names::BOOL) =>
            {
                Some(t)
            }
            (Self::Read, [p, i]) if p.is_named(names::PTR) && i.is_named(names::INT) => {
                payload(ret)
            }
            (Self::Borrow, [p, n, i])
                if p.is_named(names::PTR) && n.is_named(names::INT) && i.is_named(names::INT) =>
            {
                payload(ret)
            }
            _ => None,
        }
    }
}

fn payload(ret: &Type) -> Option<&Type> {
    let Type::Con { name, args } = ret else {
        return None;
    };
    let [value, error] = args.as_slice() else {
        return None;
    };
    (name == names::RESULT && error.is_named(names::STRING)).then_some(value)
}

/// Recognise and validate a checked memory declaration for both checking and emission.
///
/// # Errors
/// Returns a diagnostic for an invalid signature or a non-C element type.
pub fn declaration(
    name: &str,
    params: &[Type],
    ret: &Type,
    lookup: &impl Fn(&str) -> Option<RecordDescriptor>,
) -> Result<Option<(Access, FfiFieldKind)>, String> {
    let Some(access) = Access::parse(name) else {
        return Ok(None);
    };
    let ty = access.element(params, ret).ok_or_else(|| {
        format!(
            "Extern `{name}` has the wrong signature. Declare it as `{}`.",
            access.expected()
        )
    })?;
    let kind = classify_field(name, "element", ty, lookup, &mut Vec::new())
        .map_err(|err| match &err {
            super::FfiRecordError::InvalidField { record, .. } if record == name =>
                format!("Extern `{name}` cannot copy `{ty}`. Use a fixed-width scalar, Ptr or a C-compatible record."),
            _ => super::record_error_message(name, &err),
        })?;
    Ok(Some((access, kind)))
}
