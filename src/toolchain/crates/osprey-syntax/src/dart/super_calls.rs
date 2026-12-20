//! Calls from a vtable subclass method to its own class's methods and to
//! `super` ([FLAVOR-DART-SUBCLASS]). Every concrete class re-lowers each
//! inherited method against its own receiver (`X_m`), so inside `X`'s copy a
//! call `k(…)` or `this.k(…)` is exactly Dart's virtual dispatch as a direct
//! call to `X_k`. `super.k(…)` inside a body written in class `Y` runs the
//! nearest ancestor `Z` of `Y` that implements `k`; that body is lowered once
//! more against `X`'s receiver as `X__super_Z_k`.
use super::ast::{DartArg, DartExpr, DartFn, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use osprey_ast::{Expr, Position};
use std::collections::BTreeSet;

/// The class whose method copies are being lowered, and the class that wrote
/// the body in progress.
#[derive(Clone, Default)]
pub(super) struct SelfDispatch {
    class: String,
    methods: BTreeSet<String>,
    owner: String,
    /// `(Z, k)` super bodies the lowered copies call.
    needed: BTreeSet<(String, String)>,
    /// The instance getters of a plain class ([FLAVOR-DART-METHODS]); `None`
    /// for a vtable subclass's copies.
    plain_getters: Option<BTreeSet<String>>,
}

impl SelfDispatch {
    pub(super) fn has_method(&self, name: &str) -> bool {
        self.methods.contains(name)
    }

    pub(super) fn new(class: &str, methods: &[DartFn]) -> Self {
        Self {
            class: class.to_owned(),
            methods: methods.iter().map(|m| m.name.clone()).collect(),
            owner: class.to_owned(),
            needed: BTreeSet::new(),
            plain_getters: None,
        }
    }

    /// The members of a plain class, whose own methods are `Class_m`.
    pub(super) fn plain(class: &str, methods: &[DartFn]) -> Self {
        let getters = methods
            .iter()
            .filter(|m| m.is_getter)
            .map(|m| m.name.clone())
            .collect();
        Self {
            plain_getters: Some(getters),
            ..Self::new(class, methods)
        }
    }

    pub(super) fn class(&self) -> &str {
        &self.class
    }

    pub(super) fn is_plain(&self) -> bool {
        self.plain_getters.is_some()
    }

    pub(super) fn has_getter(&self, name: &str) -> bool {
        self.plain_getters
            .as_ref()
            .is_some_and(|getters| getters.contains(name))
    }
}

/// The function holding class `class`'s copy of `definer`'s `method`, run
/// for `super`.
pub(super) fn super_fn_name(class: &str, definer: &str, method: &str) -> String {
    format!("{class}__super_{definer}_{method}")
}

impl ProjectIndex {
    /// The nearest class in `class`'s chain (itself included) whose `method`
    /// has a body.
    pub(super) fn method_definer(&self, class: &str, method: &str) -> Option<String> {
        self.instantiated_ancestors(class)
            .into_iter()
            .rev()
            .find(|(cls, _)| implements(cls.methods.as_slice(), method))
            .map(|(cls, _)| cls.name.clone())
    }

    /// The nearest class in `class`'s chain declaring instance `method`,
    /// abstract or not: its parameter list is the call's signature.
    pub(super) fn member_declarer(&self, class: &str, method: &str) -> Option<String> {
        self.instantiated_ancestors(class)
            .into_iter()
            .rev()
            .find(|(cls, _)| cls.methods.iter().any(|m| m.name == method && !m.is_static))
            .map(|(cls, _)| cls.name.clone())
    }

    /// Whether a call through `class` omits a parameter whose default value
    /// differs between `method`'s declarations below `class`: Dart applies the
    /// runtime implementation's default, which the call site cannot know.
    fn overridden_defaults_differ(&self, class: &str, method: &str, args: &[DartArg]) -> bool {
        let Some(declared) = self
            .member_declarer(class, method)
            .and_then(|declarer| self.method_in(class, &declarer, method))
        else {
            return false;
        };
        let positional = args.iter().filter(|a| a.name.is_none()).count();
        let omitted: Vec<_> = declared
            .params
            .iter()
            .enumerate()
            .filter(|(index, param)| {
                *index >= positional && !args.iter().any(|a| a.name.as_deref() == Some(&param.name))
            })
            .map(|(_, param)| (param.name.as_str(), unpositioned(param.default.as_ref())))
            .collect();
        if omitted.is_empty() {
            return false;
        }
        self.classes
            .values()
            .filter(|(_, c)| {
                self.instantiated_ancestors(&c.name)
                    .iter()
                    .any(|(ancestor, _)| ancestor.name == class)
            })
            .filter_map(|(_, c)| c.methods.iter().find(|m| m.name == method && !m.is_static))
            .any(|other| {
                omitted.iter().any(|(name, default)| {
                    let theirs = other.params.iter().find(|p| p.name == *name);
                    theirs.map(|p| unpositioned(p.default.as_ref())).as_ref() != Some(default)
                })
            })
    }

    /// The implementation `super.method` reaches from a body written in
    /// `owner`: the nearest implementer before `owner` in `class`'s chain,
    /// where each applied mixin sits between its class and that superclass.
    fn super_definer(&self, class: &str, owner: &str, method: &str) -> Option<String> {
        self.instantiated_ancestors(class)
            .into_iter()
            .rev()
            .skip_while(|(cls, _)| cls.name != owner)
            .skip(1)
            .find(|(cls, _)| implements(cls.methods.as_slice(), method))
            .map(|(cls, _)| cls.name.clone())
    }

    /// `definer`'s `method`, specialized to `class`'s instantiation of it.
    pub(super) fn method_in(&self, class: &str, definer: &str, method: &str) -> Option<DartFn> {
        let (cls, instance) = self
            .instantiated_ancestors(class)
            .into_iter()
            .find(|(cls, _)| cls.name == definer)?;
        let found = cls.methods.iter().find(|m| m.name == method)?.clone();
        Some(super::generic_hierarchy::specialize_method(
            found, cls, &instance,
        ))
    }
}

fn implements(methods: &[DartFn], method: &str) -> bool {
    methods
        .iter()
        .any(|m| m.name == method && !m.is_static && m.body.is_some())
}

impl Lowerer<'_> {
    /// `k(…)`, `this.k(…)` or `super.k(…)` inside a subclass method copy.
    pub(super) fn lower_self_call(
        &mut self,
        callee: &DartExpr,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let (function, definer, method) = self.self_call_target(callee, pos)?;
        let key = format!("{definer}#{method}");
        let (mut arguments, named_arguments) =
            self.lower_static_call_args_with(&key, args, |value| value);
        arguments.insert(0, Expr::Identifier("this".to_owned()));
        let mut func = Expr::Identifier(function);
        if !type_args.is_empty() {
            let limit = self
                .project
                .and_then(|p| p.classes.get(&definer))
                .and_then(|(_, c)| c.methods.iter().find(|m| !m.is_static && m.name == method))
                .map_or(0, |m| m.type_params.len());
            if limit > 0 {
                let mut targs = self.copy_class_type_args();
                targs.extend(type_args.iter().take(limit).map(|t| self.lower_type(t)));
                func = Expr::TypeApply {
                    function: Box::new(func),
                    type_args: targs,
                    position: Some(pos),
                };
            }
        }
        Some(Expr::Call {
            function: Box::new(func),
            arguments,
            named_arguments,
        })
    }

    /// A family method copy lists its class's type parameters before the
    /// method's own, so an explicit call instantiates those first.
    fn copy_class_type_args(&self) -> Vec<osprey_ast::TypeExpr> {
        let class = self
            .self_dispatch
            .as_ref()
            .filter(|dispatch| !dispatch.is_plain())
            .and_then(|dispatch| self.project.and_then(|p| p.classes.get(dispatch.class())));
        class.map_or_else(Vec::new, |(_, class)| {
            class
                .type_params
                .iter()
                .map(|name| {
                    self.lower_type(&DartType::Named {
                        name: name.clone(),
                        args: Vec::new(),
                        pos: Position::default(),
                    })
                })
                .collect()
        })
    }

    /// Arguments of `target.method(…)` in the declared order with defaults
    /// filled, when `target`'s declared class implements `method`; a vtable
    /// slot takes every parameter positionally.
    pub(super) fn lower_method_call_args(
        &mut self,
        target: &DartExpr,
        method: &str,
        args: &[DartArg],
        pos: Position,
    ) -> (Vec<Expr>, Vec<osprey_ast::NamedArgument>) {
        let declared = match self.expression_type_hint(target) {
            Some(DartType::Named { name, .. }) => Some(name),
            Some(DartType::Nullable(inner)) => match *inner {
                DartType::Named { name, .. } => Some(name),
                _ => None,
            },
            _ => None,
        };
        let Some((class, definer)) = declared.and_then(|class| {
            let definer = self.project?.member_declarer(&class, method)?;
            Some((class, definer))
        }) else {
            let ext_fn = self.receiver_member(target, method);
            if ext_fn != method
                && let Some(sig) = self
                    .project
                    .and_then(|p| p.static_sigs.get(&ext_fn))
                    .cloned()
                && sig.params.first().is_some_and(|(n, _, _, _)| n == "this")
                && let Some(rest) = sig.params.get(1..)
            {
                return self.lower_args_against_params(rest, args);
            }
            return self.lower_args(args);
        };
        let omitted_defaults_differ = self
            .project
            .is_some_and(|p| p.overridden_defaults_differ(&class, method, args));
        if omitted_defaults_differ {
            let construct = "omitting an argument whose default an override changes";
            drop(self.unlowered(construct, pos));
        }
        let key = format!("{definer}#{method}");
        self.lower_static_call_args_with(&key, args, |value| value)
    }

    /// The function a self or super call runs, its declaring class and method.
    fn self_call_target(
        &mut self,
        callee: &DartExpr,
        pos: Position,
    ) -> Option<(String, String, String)> {
        let dispatch = self.self_dispatch.as_ref()?;
        let project = self.project?;
        let (receiver, method) = match callee {
            DartExpr::Ident(k) if !self.bindings.contains_key(k) => ("this", k),
            DartExpr::Field { target, field } => match target.as_ref() {
                DartExpr::Ident(t) if t == "this" || t == "super" => (t.as_str(), field),
                _ => return None,
            },
            _ => return None,
        };
        if receiver == "this" {
            if !dispatch.methods.contains(method) {
                return None;
            }
            if dispatch.is_plain() {
                let function = super::plain_methods::member_fn_name(&dispatch.class, method);
                return Some((function, dispatch.class.clone(), method.clone()));
            }
            let definer = project.method_definer(&dispatch.class, method)?;
            return Some((
                format!("{}_{method}", dispatch.class),
                definer,
                method.clone(),
            ));
        }
        if dispatch.is_plain() {
            return None;
        }
        let Some(definer) = project.super_definer(&dispatch.class, &dispatch.owner, method) else {
            drop(self.unlowered("`super` calls to a member no superclass implements", pos));
            return None;
        };
        let class = dispatch.class.clone();
        if let Some(dispatch) = self.self_dispatch.as_mut() {
            let _ = dispatch.needed.insert((definer.clone(), method.clone()));
        }
        Some((
            super_fn_name(&class, &definer, method),
            definer,
            method.clone(),
        ))
    }

    /// Lower `method` (written in `owner`) as one of the current class's copies.
    pub(super) fn with_method_owner<T>(
        &mut self,
        owner: &str,
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = self
            .self_dispatch
            .as_mut()
            .map(|d| std::mem::replace(&mut d.owner, owner.to_owned()));
        let class = self.project.and_then(|index| index.classes.get(owner));
        let value = self.with_class_scope(class.map(|(_, class)| class), lower);
        if let (Some(dispatch), Some(previous)) = (self.self_dispatch.as_mut(), previous) {
            dispatch.owner = previous;
        }
        value
    }

    /// The super bodies requested and not yet emitted.
    pub(super) fn take_super_needs(
        &mut self,
        emitted: &BTreeSet<(String, String)>,
    ) -> Vec<(String, String)> {
        let Some(dispatch) = self.self_dispatch.as_mut() else {
            return Vec::new();
        };
        let pending = dispatch.needed.difference(emitted).cloned().collect();
        dispatch.needed.clear();
        pending
    }
}

/// Whether a lowered method copy reads its receiver `this`.
pub(super) fn reads_this(function: &osprey_ast::Stmt) -> bool {
    struct Reads(bool);
    impl osprey_ast::AstVisitor for Reads {
        fn expression(&mut self, expression: &Expr) {
            self.0 |= matches!(expression, Expr::Identifier(name) if name == "this");
        }
    }
    let mut reads = Reads(false);
    osprey_ast::walk_statement(function, &mut reads);
    reads.0
}

/// A default value's shape with source positions erased, so equal defaults
/// written at different places compare equal.
fn unpositioned(default: Option<&DartExpr>) -> String {
    let text = format!("{default:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once("Position {") {
        out.push_str(before);
        rest = after.split_once('}').map_or("", |(_, tail)| tail);
    }
    out.push_str(rest);
    out
}
