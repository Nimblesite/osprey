//! [FLAVOR-DART-SUPER-VALUES] Which constructors run for one object: the one
//! that is called, then the one each `super(…)` names, up to the last class of
//! the project, and what the parameters of each are at this object's types.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartParam, DartType, ParamFormal};
use super::generic_hierarchy::patch_type;
use super::hierarchy::ProjectIndex;
use super::lower::superclass_name;
use super::lower_context::{mentions_any_type_param, named_dart_type};
use super::lower_init::field_initializer;
use super::own_file_values::Slot;
use super::super_values::Running;
use std::collections::BTreeMap;

/// The constructor `named` of `class`, the unnamed one without a name.
pub(super) fn constructor<'c>(class: &'c DartClass, named: Option<&str>) -> Option<&'c DartCtor> {
    let mut all = class.constructors.iter();
    all.find(|ctor| ctor.named.as_deref() == named)
}

/// The `super(…)` or `super.name(…)` of `ctor`: the name and the arguments.
fn super_call(ctor: &DartCtor) -> Option<(Option<&str>, &[DartArg])> {
    ctor.initializers.iter().find_map(|initializer| {
        let DartExpr::Call { callee, args, .. } = initializer else {
            return None;
        };
        match callee.as_ref() {
            DartExpr::Ident(name) if name == "super" => Some((None, args.as_slice())),
            DartExpr::Field { target, field } => {
                matches!(target.as_ref(), DartExpr::Ident(name) if name == "super")
                    .then_some((Some(field.as_str()), args.as_slice()))
            }
            _ => None,
        }
    })
}

/// Whether `ctor` sets a field from more than the parameter of its name.
fn computes(ctor: &DartCtor) -> bool {
    let sets = |initializer| field_initializer(initializer).is_some();
    ctor.initializers.iter().any(sets)
        || ctor
            .params
            .iter()
            .any(|param| param.formal == ParamFormal::Plain || param.default.is_some())
}

/// The parameter of `ctor` that the argument labelled `label` is for, else the
/// next one of `positional`.
fn parameter<'c>(
    ctor: &'c DartCtor,
    label: Option<&str>,
    positional: &mut impl Iterator<Item = &'c DartParam>,
) -> Option<&'c DartParam> {
    let Some(label) = label else {
        return positional.next();
    };
    let mut named = ctor.params.iter().filter(|param| param.is_named);
    named.find(|param| param.argument_label() == label)
}

/// Each of `args` beside the parameter of `ctor` it is for, or `None` when one
/// is for no parameter.
pub(super) fn matched<'c, 'v>(
    ctor: &'c DartCtor,
    args: &'v [DartArg],
) -> Option<Vec<(&'c DartParam, &'v DartArg)>> {
    let mut next = positional(ctor);
    args.iter()
        .map(|arg| Some((parameter(ctor, arg.name.as_deref(), &mut next)?, arg)))
        .collect()
}

pub(super) fn super_arguments(ctor: &DartCtor) -> &[DartArg] {
    super_call(ctor).map_or(&[], |(_, args)| args)
}

fn positional(ctor: &DartCtor) -> impl Iterator<Item = &DartParam> {
    ctor.params.iter().filter(|param| !param.is_named)
}

impl ProjectIndex {
    /// The class `class` extends and the constructor of it that `ctor` calls.
    pub(super) fn super_constructor(
        &self,
        class: &DartClass,
        ctor: Option<&DartCtor>,
    ) -> Option<(&DartClass, Option<&DartCtor>)> {
        if self.cycles.contains(&class.name) {
            return None;
        }
        let (_, above) = self.classes.get(&superclass_name(class)?)?;
        let named = ctor.and_then(super_call).and_then(|(named, _)| named);
        Some((above, constructor(above, named)))
    }

    /// Whether a value of `class`'s object needs a constructor above it to run:
    /// one that gets arguments from `super(…)`, computes a field, has a body or
    /// is of a class with a declared value to run.
    pub(super) fn super_constructor_computes(
        &self,
        class: &DartClass,
        named: Option<&str>,
    ) -> bool {
        let mut level = (class, constructor(class, named));
        loop {
            let passes =
                |(named, args): (Option<&str>, &[DartArg])| named.is_some() || !args.is_empty();
            if level.1.and_then(super_call).is_some_and(passes) {
                return true;
            }
            let Some(above) = self.super_constructor(level.0, level.1) else {
                return false;
            };
            let works = |ctor| computes(ctor) || super::ctor_bodies::does_work(ctor);
            if above.1.is_some_and(works) || self.declares_functions(above.0) {
                return true;
            }
            level = above;
        }
    }

    /// Whether building `owner` runs a constructor that computes a field.
    pub(super) fn constructor_computes(&self, owner: &str) -> bool {
        self.classes.get(owner).is_some_and(|(_, class)| {
            class.unnamed_constructor().is_some_and(computes)
                || self.declares_functions(class)
                || self.super_constructor_computes(class, None)
        })
    }
}

/// The classes above one object, as its own type arguments make them.
pub(super) struct Chain<'a> {
    pub(super) index: &'a ProjectIndex,
    levels: Vec<(&'a DartClass, DartType)>,
    pub(super) fields: BTreeMap<String, DartType>,
    /// The type parameters of the object's class that no argument stands for.
    open: &'a [String],
}

impl<'a> Chain<'a> {
    /// The chain of `owner<type_args>`. Without type arguments, only a nullable
    /// type may name a type parameter: `T` says nothing of a value there.
    pub(super) fn new(
        index: &'a ProjectIndex,
        owner: &'a DartClass,
        type_args: &[DartType],
    ) -> Self {
        let applied = DartType::Named {
            name: owner.name.clone(),
            args: type_args.to_vec(),
            pos: owner.pos,
        };
        let apply = |ty: &DartType| patch_type(ty, owner, &applied, &[]);
        let levels = index.instantiated_ancestors(&owner.name).into_iter();
        let mut chain = Self {
            index,
            levels: levels.map(|(class, ty)| (class, apply(&ty))).collect(),
            fields: BTreeMap::new(),
            open: if type_args.is_empty() {
                &owner.type_params
            } else {
                &[]
            },
        };
        for field in index.inherited_fields(&owner.name) {
            if let Some(ty) = field.ty.as_ref().and_then(|ty| chain.known(apply(ty))) {
                drop(chain.fields.insert(field.name, ty));
            }
        }
        chain
    }

    /// The chain above `class` inside its own file, where its type parameters
    /// are in scope.
    pub(super) fn within(index: &'a ProjectIndex, class: &'a DartClass) -> Self {
        let args = class.type_params.iter();
        let args: Vec<DartType> = args.map(|name| named_dart_type(name, class.pos)).collect();
        Self::new(index, class, &args)
    }

    /// Each value written in `ctor`, and the type of what it goes to.
    pub(super) fn written_values(
        &self,
        class: &'a DartClass,
        ctor: &'a DartCtor,
    ) -> Vec<(Slot<'a>, &'a DartExpr, Option<DartType>)> {
        let mut values = Vec::new();
        for param in &ctor.params {
            if let Some(default) = &param.default {
                let ty = self.parameter_type(class, ctor, param);
                values.push((Slot::Default(&param.name), default, ty));
            }
        }
        for (field, value) in ctor.initializers.iter().filter_map(field_initializer) {
            values.push((Slot::Field(field), value, self.fields.get(field).cloned()));
        }
        if let Some((above, Some(called))) = self.index.super_constructor(class, Some(ctor)) {
            let args = super_arguments(ctor);
            for (at, (param, arg)) in matched(called, args).into_iter().flatten().enumerate() {
                let ty = self.parameter_type(above, called, param);
                values.push((Slot::Super(at), &arg.value, ty));
            }
        }
        values
    }

    fn known(&self, ty: DartType) -> Option<DartType> {
        let nullable = matches!(ty, DartType::Nullable(_));
        (nullable || !mentions_any_type_param(&ty, self.open)).then_some(ty)
    }

    /// The type of `param`, which `this.x` and `super.x` may leave out.
    pub(super) fn parameter_type(
        &self,
        class: &DartClass,
        ctor: &DartCtor,
        param: &DartParam,
    ) -> Option<DartType> {
        let Some(ty) = &param.ty else {
            return match param.formal {
                ParamFormal::Plain => None,
                ParamFormal::This => self.fields.get(&param.name).cloned(),
                ParamFormal::Super => {
                    let (above, called) = self.index.super_constructor(class, Some(ctor))?;
                    self.parameter_type(above, called?, forwarded(ctor, param, called?)?)
                }
            };
        };
        let instance = self
            .levels
            .iter()
            .find(|(level, _)| level.name == class.name);
        self.known(instance.map_or_else(
            || ty.clone(),
            |(level, instance)| patch_type(ty, level, instance, &[]),
        ))
    }

    pub(super) fn typed_parameters(&self, run: &Running<'_>) -> Vec<DartParam> {
        let Some(ctor) = run.ctor else {
            return Vec::new();
        };
        let typed = |param: &DartParam| DartParam {
            ty: self.parameter_type(run.class, ctor, param),
            ..param.clone()
        };
        ctor.params.iter().map(typed).collect()
    }
}

/// The parameter of the constructor `above` that `ctor`'s `super.x` fills.
pub(super) fn forwarded<'c>(
    ctor: &DartCtor,
    param: &DartParam,
    above: &'c DartCtor,
) -> Option<&'c DartParam> {
    if param.is_named {
        return parameter(above, Some(param.argument_label()), &mut std::iter::empty());
    }
    let mut formals = positional(ctor).filter(|formal| formal.formal == ParamFormal::Super);
    let at = formals.position(|formal| formal.name == param.name)?;
    positional(above).nth(at)
}
