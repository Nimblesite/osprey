//! Bridges Hindley-Milner inference ([`osprey_types`]) to the backend's LLVM
//! type lattice. Inference runs to completion before emission starts and lands
//! in a finished table ([`ProgramTypes`]); this module just maps an inferred
//! [`Type`] to the [`LType`] the value travels as, so emission never threads
//! inference state. Unresolved/polymorphic variables degrade to `i64`, matching
//! the C runtime's uniform machine-word representation for generic values.

use crate::llty::LType;
use osprey_types::numeric::Numeric;
use osprey_types::{names, ProgramTypes, Type};

/// The tag spelling of a container's element type argument when inference
/// resolved it concretely — the input to an element-typed owner tag
/// ([`crate::llty::elem_tagged_owner`]). A still-polymorphic element has no
/// type to record, so its container stays untagged.
///
/// A nested container records its own descriptor, so `List<List<int>>` reaches
/// the backend as `List#List#i64` and an element read out of it is still a
/// list. Recording only the element's `LType` collapsed every handle element to
/// the bare owner, which is what made `listGet(rows, i)` on a `List<List<int>>`
/// answer an untyped machine word.
pub(crate) fn elem_tag(prog: &ProgramTypes, elem: Option<&Type>) -> Option<String> {
    // A `Result` is a block of its own, and [`ltype_of`] names what is in it:
    // tagged by that, a list of `Result<any, _>` took its blocks for boxes.
    let ty = elem.filter(|ty| !ty.is_named(names::RESULT))?;
    let owner = owner_name(prog, ty);
    // A nominal handle element keeps its pointer identity even while its type
    // parameters are still open: `Tree<T>` is always a pointer to a `Tree`
    // block, so `List<Tree<T>>` can record `Tree` as the element owner instead
    // of degrading to an untagged `List` whose `listGet` answers a bare `i64`
    // storage word (and a `?:` default beside it then disagrees on type).
    // Shaped generic-record tags (`Envelope#i64`) are excluded: with an open
    // parameter their slots are machine-word guesses, not the real layout.
    let recordable = owner.as_ref().is_some_and(|owner| {
        !osprey_types::has_type_var(ty) || (ltype_of(ty) == LType::Ptr && !owner.contains('#'))
    });
    if recordable {
        return owner;
    }
    if osprey_types::has_type_var(ty) {
        return None;
    }
    Some(crate::llty::scalar_spelling(ltype_of(ty)).to_string())
}

/// Map an inferred type to the LLVM type a runtime value of it travels as.
pub(crate) fn ltype_of(ty: &Type) -> LType {
    match ty {
        Type::Con { name, args } => ltype_of_con(name, args),
        // A function reference is a code pointer; values never hold one directly
        // in the lowered programs (calls are direct), so treat as a handle.
        // Records and unions are runtime handles too.
        Type::Fun { .. } | Type::Record { .. } | Type::Union { .. } => LType::Ptr,
        Type::Var(_) => LType::I64,
    }
}

/// Whether a value of `ty` is a heap block that ARC counts. A `Result` is a
/// block of its own whatever it holds, while [`ltype_of`] names the type inside
/// it: asked alone, that called a `Result<int, _>` a bare number, and lists kept
/// its address without a reference (#931).
pub(crate) fn is_managed(ty: &Type) -> bool {
    ty.is_named(names::RESULT) || ltype_of(ty).is_managed_ptr()
}

/// Whether `ty` is a `Result` whose success type nothing settled.
pub(crate) fn open_success(ty: &Type) -> bool {
    matches!(ty, Type::Con { name, args }
        if name == names::RESULT && matches!(args.first(), Some(Type::Var(_))))
}

fn ltype_of_con(name: &str, args: &[Type]) -> LType {
    match name {
        // Int and unit travel as a machine word. A capability is a runtime
        // identity word as well ([EFFECTS-INSTANCE]). A fiber and a channel
        // are managed handles the memory backend reclaims
        // ([CONCURRENCY-FIBER-LIFETIME], [CONCURRENCY-CHANNEL-LIFETIME]): the
        // wildcard's pointer.
        names::UNIT | names::CAPABILITY | names::DAEMON_TOKEN => LType::I64,
        // An erased `any` is a pointer to its shape-carrying box
        // ([`crate::anybox`], [TYPE-ANY]) — never a bare machine word.
        names::ANY => LType::Any,
        _ if Numeric::of_name(name).is_some() && args.is_empty() => {
            LType::Num(Numeric::of_name(name).unwrap_or(Numeric::INT))
        }
        // The built-in `Error` travels as its message.
        names::STRING => LType::Str,
        names::BOOL => LType::I1,
        // `Value::result` separately records the discriminant-bearing pointer
        // ABI; this is the success-slot type inside that block. A nested
        // `Result<Result<…>, _>` stores the inner Result as a managed pointer.
        names::RESULT => args.first().map_or(LType::I64, result_payload_ltype),
        // Collections and pointers — opaque runtime handles. A nullary user
        // type name (nominal record/union referenced by name) is also an
        // opaque handle, so the wildcard covers them all.
        _ => LType::Ptr,
    }
}

/// The owner tag of a STATEFUL HANDLE's element — what `await`/`recv` must
/// restore so the value they hand back is read as the container it is.
///
/// A handle itself has no owner (`owner_name` answers `None` for `Fiber` and
/// `Channel`: they are managed handles, not aggregates), which leaves that slot
/// free to carry the element's tag across a parameter. Without it a `List<int>`
/// received through a `Channel<List<int>>` parameter came back as an untagged
/// handle. Implements [CONCURRENCY-CHANNEL] and [CONCURRENCY-SPAWN-AWAIT].
pub(crate) fn handle_elem_owner(prog: &ProgramTypes, ty: &Type) -> Option<String> {
    let Type::Con { name, args } = ty else {
        return None;
    };
    if name != names::FIBER && name != names::CHANNEL {
        return None;
    }
    owner_name(prog, args.first()?)
}

/// The owner tag of a `Result<T, E>`'s Success payload — what an unwrapped
/// `T` must be tagged with to stay a usable handle. `None` when `ty` is not a
/// `Result`, or its payload is a scalar owning nothing.
pub(crate) fn result_payload_owner(prog: &ProgramTypes, ty: &Type) -> Option<String> {
    let Type::Con { name, args } = ty else {
        return None;
    };
    if name != names::RESULT {
        return None;
    }
    elem_tag(prog, args.first())
}

/// The Osprey owner type name to tag an aggregate value with, if `ty` is a
/// nominal record/union (so field access / match can recover its layout).
/// Scalars, collections and `Result` carry no nominal aggregate owner. A
/// `GpuBuffer<elem>` with a concrete scalar element carries the element-typed
/// tag `Gpu#<spelling>` ([`crate::gpu::GPU_TAG`]), the same convention flat
/// list literals use (`[]double`), so combinator lowering recovers the
/// element's `LType` through parameters and returns [GPU-BUFFER-ELEM].
pub(crate) fn owner_name(prog: &ProgramTypes, ty: &Type) -> Option<String> {
    match ty {
        Type::Record { name, .. } if name.is_empty() => Some(format!("__row#{ty}")),
        Type::Record { name, fields }
            if prog
                .ctors
                .get(name)
                .is_some_and(|layout| !layout.type_params.is_empty()) =>
        {
            let layout = prog.ctors.get(name)?;
            let shape: Option<Vec<_>> = layout
                .fields
                .iter()
                .map(|(field, _)| fields.get(field).map(|ty| record_slot_key(prog, ty)))
                .collect();
            shape.map(|shape| format!("{name}#{}", shape.join(",")))
        }
        Type::Record { name, .. } | Type::Union { name, .. } => {
            (!name.is_empty()).then(|| name.clone())
        }
        Type::Con { name, args } => match name.as_str() {
            scalar if Numeric::of_name(scalar).is_some() => None,
            names::STRING
            | names::BOOL
            | names::UNIT
            | names::ANY
            | names::RESULT
            | names::ITERATOR
            | names::FIBER
            | names::CHANNEL
            | names::DAEMON_TOKEN
            | names::PTR => None,
            names::GPU_BUFFER => Some(crate::gpu::buffer_owner(prog, args.first())),
            // A `List<T>` handle carries its element the same way, so a float
            // list read back through a parameter, a return or a field is
            // floats rather than the `i64` words the runtime stores it as
            // ([`crate::collections::LIST_TAG`]).
            names::LIST => Some(crate::collections::list_owner(
                elem_tag(prog, args.first()).as_deref(),
            )),
            // A `Map<K, V>` carries its VALUE the same way. Without it a map
            // that crossed a parameter or a record field lost even its
            // map-ness, so `mapGet` inside the callee saw an untagged handle
            // ([`crate::collections::MAP_TAG`]).
            names::MAP => Some(crate::collections::map_owner(
                elem_tag(prog, args.get(1)).as_deref(),
            )),
            other => Some(nominal_tag(prog, other, args)),
        },
        _ => None,
    }
}

/// The owner tag a nominal type's values carry. A GENERIC RECORD is built with
/// the concrete field types of its instantiation ([`crate::aggregate`]), so one
/// declared name covers as many layouts as the program instantiates and the tag
/// has to name the instantiation. A value that crossed a parameter, a list, a
/// map or a `Result` must land back on its own layout — reading
/// `Envelope<Map<…>, int>` through the declared layout, whose `T` and `U` slots
/// are machine words, loads a pointer field as an integer.
fn nominal_tag(prog: &ProgramTypes, name: &str, args: &[Type]) -> String {
    record_shape(prog, name, args).unwrap_or_else(|| name.to_string())
}

/// The layout name of one generic-record instantiation, or `None` when `name`
/// is not a generic record. Implements [TYPE-GENERICS-DECL].
pub(crate) fn record_shape(prog: &ProgramTypes, name: &str, args: &[Type]) -> Option<String> {
    let layout = prog.ctors.get(name)?;
    if !layout.owner_is_record || layout.type_params.is_empty() {
        return None;
    }
    let shape: Vec<String> = layout
        .fields
        .iter()
        .map(|(_, t)| record_slot_key(prog, &substituted(t, args)))
        .collect();
    Some(format!("{name}#{}", shape.join(",")))
}

fn record_slot_key(prog: &ProgramTypes, ty: &Type) -> String {
    let mut value = crate::llty::Value::new("", ltype_of(ty));
    value.result_inner = result_inner(ty);
    value.payload_owner = match ty {
        Type::Con { name, args } if name == names::RESULT => {
            args.first().and_then(|inner| owner_name(prog, inner))
        }
        _ => None,
    };
    let held = match ty {
        Type::Record { name, .. } | Type::Con { name, .. } => Some(name.as_str()),
        _ => None,
    };
    crate::llty::record_slot_key(&value, record_owner(prog, held))
}

/// The declared record name `owner` belongs to, generic instantiation
/// (`Four#…`) included; `None` for anything that is not a record. Only the
/// declared name goes into a slot key, so a recursive record never recurses.
pub(crate) fn record_owner<'o>(prog: &ProgramTypes, owner: Option<&'o str>) -> Option<&'o str> {
    owner.and_then(|o| o.split('#').next()).filter(|name| {
        prog.ctors
            .get(*name)
            .is_some_and(|layout| layout.owner_is_record)
    })
}

/// Replace each erased type parameter with the type argument at its position
/// (`osprey_types` `erased_var`).
pub(crate) fn substituted(ty: &Type, args: &[Type]) -> Type {
    osprey_types::map_type_vars(ty, &mut |id| {
        let argument = usize::try_from(id).ok().and_then(|index| args.get(index));
        argument.cloned().unwrap_or(Type::Var(id))
    })
}

/// The type NAME a runtime value of `ty` provably carries as a heap
/// constructor block, if any — the [`crate::meta::MetaField::PtrDirect`]
/// proof obligation. The caller must still check the name against the
/// declared-union table (and the extern-return poison set): only then is
/// "every value of this type is a constructor-built ARC body or NULL" true.
/// A `Result<T, E>` is its own discriminated block and therefore does not prove
/// that the outer value is a heap value of `T`.
pub(crate) fn proven_heap_name(ty: &Type) -> Option<&str> {
    match ty {
        Type::Con { name, .. } if name == names::RESULT => None,
        // A declared union or any other named constructor: the name IS the proof.
        Type::Union { name, .. } | Type::Con { name, .. } => Some(name),
        _ => None,
    }
}

/// When `ty` is `Result<T, E>`, the inner success type `T` as an [`LType`].
/// Used to carry the `{ T, i8 }*` Result block across call/return boundaries.
fn result_payload_ltype(payload: &Type) -> LType {
    if payload.is_named(names::RESULT) {
        LType::Ptr
    } else {
        ltype_of(payload)
    }
}

pub(crate) fn result_inner(ty: &Type) -> Option<LType> {
    match ty {
        Type::Con { name, args } if name == names::RESULT => args.first().map(result_payload_ltype),
        _ => None,
    }
}

/// Whether a function type yields a concrete closure ABI: every parameter and
/// return are variable-free. Result returns keep their wrapper in the ABI.
/// A `Result`'s failure travels in one pointer slot whatever its type is, so a
/// failure type that is still open does not keep the closure generic.
/// Implements [TYPE-FN-CLOSURE].
pub(crate) fn fn_value_concrete(ty: &Type) -> bool {
    match ty {
        Type::Fun { params, ret } => {
            params.iter().all(abi_shape_concrete) && abi_shape_concrete(ret)
        }
        _ => false,
    }
}

/// Whether a type's ABI shape is concrete: every part that actually travels in
/// the value representation is variable-free. A `Result`'s failure is skipped: its
/// slot is one pointer whatever its type is.
pub(crate) fn abi_shape_concrete(ty: &Type) -> bool {
    match ty {
        Type::Var(_) => false,
        Type::Con { name, args } if name == names::RESULT => {
            args.first().is_none_or(abi_shape_concrete)
        }
        Type::Con { args, .. } => args.iter().all(abi_shape_concrete),
        Type::Fun { params, ret } => {
            params.iter().all(abi_shape_concrete) && abi_shape_concrete(ret)
        }
        Type::Record { fields, .. } => fields.values().all(abi_shape_concrete),
        Type::Union { variants, .. } => variants.iter().all(abi_shape_concrete),
    }
}

/// The representation of `ty`: its success type, without the failure of a Result,
/// which travels in one slot whatever its type is. Fresh error variables never
/// change the emitted ABI.
pub(crate) fn abi_spelling(ty: &Type) -> String {
    spelled(ty, &|_| None)
}

/// What one emitted body of a generic function is compiled for: [`abi_spelling`], and
/// the type of each failure that is not text. An arm reads the failure at its type, so
/// a call that fails with an int and one that fails with a text do not share a body.
/// A failure type that nothing settled is that of no failure ([ERR-PAYLOAD]).
pub(crate) fn instance_spelling(ty: &Type) -> String {
    spelled(ty, &|failure| {
        let text = matches!(failure, Type::Var(_)) || failure.is_named(names::STRING);
        (!text).then(|| osprey_types::render_with_holes(failure))
    })
}

fn spelled(ty: &Type, failure: &impl Fn(&Type) -> Option<String>) -> String {
    match ty {
        Type::Con { name, args } if name == names::RESULT => {
            let typed = args.get(1).and_then(failure);
            let error = typed.map_or_else(String::new, |error| format!(", {error}"));
            args.first().map_or_else(
                || names::RESULT.to_string(),
                |payload| format!("Result<{}{error}>", spelled(payload, failure)),
            )
        }
        _ => ty.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{abi_shape_concrete, fn_value_concrete, Type};
    use osprey_types::names;

    fn result(ok: Type) -> Type {
        Type::Con {
            name: names::RESULT.into(),
            args: vec![ok, Type::Var(7)],
        }
    }

    fn string() -> Type {
        Type::Con {
            name: names::STRING.into(),
            args: Vec::new(),
        }
    }

    #[test]
    fn an_open_failure_type_leaves_the_closure_abi_concrete() {
        // `fn() -> Result<string, t7>`: the success type is known and the failure
        // type is still open. The ABI is concrete either way, because a failure
        // travels in one pointer slot whatever its type is.
        let closure = Type::Fun {
            params: vec![],
            ret: Box::new(result(string())),
        };
        assert!(fn_value_concrete(&closure));
    }

    #[test]
    fn an_open_success_channel_still_keeps_the_closure_generic() {
        let closure = Type::Fun {
            params: vec![],
            ret: Box::new(result(Type::Var(3))),
        };
        assert!(!fn_value_concrete(&closure));
    }

    #[test]
    fn an_open_parameter_still_keeps_the_closure_generic() {
        let closure = Type::Fun {
            params: vec![Type::Var(4)],
            ret: Box::new(result(string())),
        };
        assert!(!fn_value_concrete(&closure));
    }

    /// The emitted return slot of a recursively specialised function is chosen
    /// from the same shape as a closure's, so `-> Result<Term, _>` has a slot to
    /// emit and `-> Result<_, string>` does not ([TYPE-RENDER-HOLES]).
    #[test]
    fn an_open_failure_type_leaves_the_emitted_return_slot_concrete() {
        assert!(abi_shape_concrete(&result(string())));
        assert!(!abi_shape_concrete(&result(Type::Var(3))));
        assert!(!abi_shape_concrete(&Type::Var(3)));
    }

    /// [ERR-PAYLOAD] Bodies are shared by calls whose failures are text or nothing, and
    /// by no two calls whose failures are read at different types, at any depth.
    #[test]
    fn a_body_is_compiled_for_the_type_of_a_failure() {
        let of = |success: Type, error: Type| Type::con(names::RESULT, vec![success, error]);
        let int = || Type::con(names::INT, vec![]);
        let list = |of: Type| Type::con(names::LIST, vec![of]);
        let spelled = |error: Type| super::instance_spelling(&of(int(), error));
        assert_eq!(spelled(string()), spelled(Type::Var(3)));
        assert_eq!(spelled(list(Type::Var(3))), spelled(list(Type::Var(4))));
        let nested = |error: Type| super::instance_spelling(&of(of(int(), error), string()));
        for (one, other) in [
            (int(), string()),
            (int(), Type::Var(3)),
            (int(), list(int())),
            (list(int()), list(string())),
        ] {
            assert_ne!(spelled(one.clone()), spelled(other.clone()));
            assert_ne!(nested(one), nested(other));
        }
    }

    #[test]
    fn the_representation_is_spelled_with_the_success_and_without_the_failure() {
        let first = result(string());
        let second = Type::con(names::RESULT, vec![string(), Type::Var(99)]);
        let integer = result(Type::con(names::INT, vec![]));
        assert_eq!(super::abi_spelling(&first), super::abi_spelling(&second));
        assert_ne!(super::abi_spelling(&first), super::abi_spelling(&integer));
    }
}
