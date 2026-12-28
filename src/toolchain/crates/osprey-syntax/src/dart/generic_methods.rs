//! [FLAVOR-DART-GENERIC-VTABLE-METHODS] A vtable family's record holds one
//! closure per base method, and a record field has one type: a generic method
//! of the base (`U drive<U>(Animatable<U> child)`) cannot be stored as
//! declared. It gets one slot per type-argument tuple its call sites
//! instantiate it at, so the project is lowered once to find them before it
//! is lowered for output (#755).
use super::ast::{DartArg, DartClass, DartExpr, DartFn, DartParam, DartType};
use super::field_rows::method_closes_row;
use super::hierarchy::ProjectIndex;
use super::hierarchy_lower::{method_closure_expr, method_fn_type_string};
use super::lower::{dart_type_string, Lowerer};
use super::lower_context::substitute_type;
use super::lower_runtime_type::is_closed;
use super::nullable;
use osprey_ast::{
    generated_site, Expr, FieldAssignment, Position, TypeField, LAST_GENERATED_ORDINAL,
};
use std::collections::BTreeMap;

/// The type-argument tuples each family's generic methods are called at, by
/// `(root, method)` then by the tuple's encoded spelling.
pub(super) type GenericSlots = BTreeMap<(String, String), BTreeMap<String, Vec<DartType>>>;

const ARITY: &str =
    "a generic method called with a different number of type arguments than it declares";
const UNDETERMINED: &str =
    "a generic method of an abstract class called without the type arguments \
    its arguments leave open (write them, as in `drive<double>(…)`)";
const OPEN: &str = "a generic method of an abstract class called at a type parameter of the \
    enclosing declaration, which its family record cannot hold";

impl ProjectIndex {
    /// Whether a vtable family's base declares a generic method, which its
    /// record holds only per instantiation.
    pub(super) fn has_generic_vtable_methods(&self) -> bool {
        self.vtable_bases
            .values()
            .any(|base| base.methods.iter().any(|m| !m.type_params.is_empty()))
    }

    /// The family base's generic `method` reached through a `class` value,
    /// specialized as `class` instantiates the base, with the family root.
    pub(super) fn generic_base_method(
        &self,
        class: &str,
        method: &str,
    ) -> Option<(String, DartFn)> {
        let root = self.vtable_family(class)?;
        let generic = self
            .vtable_bases
            .get(&root)?
            .methods
            .iter()
            .any(|m| m.name == method && !m.type_params.is_empty());
        generic
            .then(|| self.method_in(class, &root, method))
            .flatten()
            .map(|method| (root, method))
    }

    /// Remember that `root`'s generic `method` is called at `args`, answered
    /// as the slot's spelling: the arguments as `root`'s module names them.
    fn record_instantiation(&self, root: &str, method: &str, args: &[DartType]) -> String {
        let resolved: Vec<_> = args
            .iter()
            .map(|arg| self.resolve_slot_type(root, arg, 0))
            .collect();
        let key = encode(&resolved);
        let _ = self
            .generic_slots
            .borrow_mut()
            .entry((root.to_owned(), method.to_owned()))
            .or_default()
            .entry(key.clone())
            .or_insert(resolved);
        key
    }

    /// Every type-argument tuple `root`'s generic `method` is called at, each
    /// with its slot's spelling, in a stable order.
    fn generic_instantiations(&self, root: &str, method: &str) -> Vec<(String, Vec<DartType>)> {
        self.generic_slots
            .borrow()
            .get(&(root.to_owned(), method.to_owned()))
            .map_or_else(Vec::new, |slots| {
                slots
                    .iter()
                    .map(|(key, args)| (key.clone(), args.clone()))
                    .collect()
            })
    }

    /// The record fields `root`'s generic `method` adds: one per instantiation.
    pub(super) fn generic_slot_fields(&self, root: &str, method: &DartFn) -> Vec<TypeField> {
        let type_params = self
            .classes
            .get(root)
            .map(|(_, class)| class.type_params.as_slice());
        self.generic_instantiations(root, &method.name)
            .into_iter()
            .map(|(key, args)| {
                let method = instantiate(method, &args);
                TypeField {
                    name: slot_name(&method.name, &key),
                    ty: method_fn_type_string(&method),
                    constraint: None,
                    effects: method_closes_row(&method, type_params.unwrap_or(&[])).then(Vec::new),
                }
            })
            .collect()
    }

    /// The slots a constructed `class` fills for its copy of `method`. Each
    /// has a place of its own, because the checker keeps one type for each
    /// place a function is written at. They count down from the last place, as
    /// `Lowerer::temp_pos` counts up from the first.
    pub(super) fn generic_slot_assignments(
        &self,
        class: &str,
        method: &DartFn,
        impl_method: Option<&DartFn>,
    ) -> Vec<FieldAssignment> {
        let Some(root) = self.vtable_family(class) else {
            return Vec::new();
        };
        self.generic_instantiations(&root, &method.name)
            .into_iter()
            .zip((0..=LAST_GENERATED_ORDINAL).rev())
            .map(|((key, args), ordinal)| {
                let mut instantiated = instantiate(method, &args);
                instantiated.pos = generated_site(method.pos, ordinal);
                let implementation = impl_method.map(|method| instantiate(method, &args));
                FieldAssignment {
                    name: slot_name(&method.name, &key),
                    value: method_closure_expr(class, &instantiated, implementation.as_ref()),
                }
            })
            .collect()
    }
}

/// `method` with its own type parameters replaced by `args`.
fn instantiate(method: &DartFn, args: &[DartType]) -> DartFn {
    let map: BTreeMap<String, DartType> = method
        .type_params
        .iter()
        .cloned()
        .zip(args.iter().cloned())
        .collect();
    let mut method = method.clone();
    method.type_params.clear();
    for param in &mut method.params {
        param.ty = param.ty.take().map(|ty| substitute_type(&ty, &map));
    }
    method.return_type = method
        .return_type
        .take()
        .map(|ty| substitute_type(&ty, &map));
    method
}

/// The record slot `root`'s generic `method` called at `key` lives in.
fn slot_name(method: &str, key: &str) -> String {
    format!("__dart#{method}#{key}")
}

/// A type-argument tuple spelled with the bytes a record field name shares
/// with an identifier: every other byte as `_x` and two hex digits, so
/// distinct tuples never spell alike.
fn encode(args: &[DartType]) -> String {
    let spelled = args
        .iter()
        .map(dart_type_string)
        .collect::<Vec<_>>()
        .join(",");
    spelled
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                char::from(byte).to_string()
            } else {
                format!("_x{byte:02x}")
            }
        })
        .collect()
}

/// Each declared parameter with the argument the call gives it, by name or
/// position.
fn call_arguments<'a>(
    method: &'a DartFn,
    args: &'a [DartArg],
) -> Vec<(&'a DartParam, &'a DartExpr)> {
    let mut positional = args.iter().filter(|arg| arg.name.is_none());
    method
        .params
        .iter()
        .filter_map(|param| {
            let arg = if param.is_named {
                args.iter()
                    .find(|arg| arg.name.as_deref() == Some(param.name.as_str()))?
            } else {
                positional.next()?
            };
            Some((param, &arg.value))
        })
        .collect()
}

/// Bind the type parameters `pattern` mentions to the types `actual` shows
/// in the same positions, as far as `actual`'s static type tells.
fn unify(
    index: &ProjectIndex,
    pattern: &DartType,
    actual: &DartType,
    tparams: &[String],
    bindings: &mut BTreeMap<String, DartType>,
) {
    let given = actual;
    let actual = DartType::non_nullable(given);
    match pattern {
        DartType::Named { name, args, .. } if args.is_empty() && tparams.contains(name) => {
            if !is_erased(actual) {
                // One `T?` among the arguments for `T` makes every one a `T?`.
                let bound = bindings
                    .entry(name.clone())
                    .or_insert_with(|| given.clone());
                if matches!(given, DartType::Nullable(_)) && !matches!(bound, DartType::Nullable(_))
                {
                    *bound = DartType::Nullable(Box::new(bound.clone()));
                }
            }
        }
        DartType::Nullable(inner) => unify(index, inner, actual, tparams, bindings),
        DartType::Named { name, args, .. } => {
            if let Some(DartType::Named { args: view, .. }) =
                index.instantiated_supertype(actual, name)
                && view.len() == args.len()
            {
                for (pattern, actual) in args.iter().zip(view) {
                    unify(index, pattern, &actual, tparams, bindings);
                }
            }
        }
        DartType::Function { params, ret, .. } => {
            if let DartType::Function {
                params: actual_params,
                ret: actual_ret,
                ..
            } = actual
                && params.len() == actual_params.len()
            {
                for (pattern, actual) in params.iter().zip(actual_params) {
                    unify(index, pattern, actual, tparams, bindings);
                }
                unify(index, ret, actual_ret, tparams, bindings);
            }
        }
    }
}

fn is_erased(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, args, .. } if args.is_empty() && matches!(name.as_str(), "dynamic" | "void"))
}

impl Lowerer<'_> {
    /// The family base's generic `member` a member access on `target` reaches.
    pub(super) fn family_generic_method(
        &self,
        target: &DartExpr,
        member: &str,
    ) -> Option<(String, DartFn)> {
        let hint = self.expression_type_hint(target)?;
        let DartType::Named { name, .. } = DartType::non_nullable(&hint) else {
            return None;
        };
        self.project?.generic_base_method(name, member)
    }

    /// The type of `Box(1)`, a call of the constructor `named` of the generic
    /// `class`, as far as its arguments fix every type argument.
    pub(super) fn inferred_instance(
        &self,
        class: &DartClass,
        named: Option<&str>,
        args: &[DartArg],
        pos: Position,
    ) -> Option<DartType> {
        let mut constructors = class.constructors.iter();
        let constructor = constructors.find(|ctor| ctor.named.as_deref() == named)?;
        let typed = |param: &DartParam| {
            let mut fields = class.fields.iter();
            let field = fields.find(|field| param.initializes_field() && field.name == param.name);
            let ty = param.ty.clone().or_else(|| field?.ty.clone());
            DartParam {
                ty,
                ..param.clone()
            }
        };
        let made = DartFn {
            is_static: true,
            is_getter: false,
            is_setter: false,
            name: class.name.clone(),
            type_params: class.type_params.clone(),
            params: constructor.params.iter().map(typed).collect(),
            return_type: None,
            body: None,
            receiver_tests: Vec::new(),
            pos,
            start: 0,
        };
        Some(DartType::Named {
            name: class.name.clone(),
            args: self.generic_instantiation(&made, &[], args).ok()?,
            pos,
        })
    }

    /// The type arguments a call of the generic `method` fixes: those it
    /// writes, else what its arguments' static types determine.
    pub(super) fn generic_instantiation(
        &self,
        method: &DartFn,
        type_args: &[DartType],
        args: &[DartArg],
    ) -> Result<Vec<DartType>, &'static str> {
        if !type_args.is_empty() {
            return if type_args.len() == method.type_params.len() {
                Ok(type_args.to_vec())
            } else {
                Err(ARITY)
            };
        }
        let fallback = ProjectIndex::default();
        let index = self.project.unwrap_or(&fallback);
        let mut bindings = BTreeMap::new();
        for (param, value) in call_arguments(method, args) {
            if let (Some(pattern), Some(actual)) =
                (param.ty.as_ref(), self.expression_type_hint(value))
            {
                unify(index, pattern, &actual, &method.type_params, &mut bindings);
            }
        }
        method
            .type_params
            .iter()
            .map(|name| match bindings.get(name) {
                Some(bound) if is_closed(index, bound) => Ok(bound.clone()),
                Some(_) => Err(OPEN),
                None => Err(UNDETERMINED),
            })
            .collect()
    }

    /// `target.method(args)` on a family value whose base declares the
    /// generic `method`: a call through the slot for the type arguments this
    /// call fixes.
    pub(super) fn lower_generic_vtable_call(
        &mut self,
        target: &DartExpr,
        root: &str,
        method: &DartFn,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Expr {
        let instantiation = match self.generic_instantiation(method, type_args, args) {
            Ok(instantiation) => instantiation,
            Err(construct) => return self.unlowered(construct, pos),
        };
        let Some(index) = self.project else {
            return self.unlowered(UNDETERMINED, pos);
        };
        let key = index.record_instantiation(root, &method.name, &instantiation);
        let slot = slot_name(&method.name, &key);
        let (arguments, named) = self.lower_method_call_args(target, &method.name, args, pos);
        let receiver = self.lower_expr(target);
        if nullable::is_raise(&receiver) {
            return receiver;
        }
        if !named.is_empty() {
            return self.unlowered(
                "named arguments to a generic method of an abstract class",
                pos,
            );
        }
        Expr::MethodCall {
            target: Box::new(receiver),
            method: slot,
            arguments,
            named_arguments: Vec::new(),
        }
    }
}
