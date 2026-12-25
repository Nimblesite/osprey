//! [FLAVOR-DART-SUPER-VALUES] What the constructors of a class and of the
//! classes above it give the fields of one object. Each constructor runs with
//! its own arguments: in `Kid(String n) : super(n, legs: 2)` the class above
//! binds both to its own parameters before its initializers read them.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartParam, DartType, ParamFormal};
use super::lower::{dart_type_string, Lowerer};
use super::lower_init::field_initializer;
use super::own_file_values::Slot;
use super::super_chain::{constructor, forwarded, matched, super_arguments, Chain};
use osprey_ast::{Expr, FieldAssignment, Position, Stmt};

/// A constructor as it runs: its class and the argument each parameter got.
pub(super) struct Running<'a> {
    pub(super) class: &'a DartClass,
    pub(super) ctor: Option<&'a DartCtor>,
    pub(super) given: Vec<FieldAssignment>,
}

/// What the constructors gave the fields, after `ran`.
#[derive(Default)]
pub(super) struct Constructed {
    pub(super) ran: Vec<Stmt>,
    pub(super) fields: Vec<FieldAssignment>,
}

impl Constructed {
    pub(super) fn has(&self, name: &str) -> bool {
        self.fields.iter().any(|field| field.name == name)
    }

    pub(super) fn take(&mut self, name: &str) -> Option<Expr> {
        let at = self.fields.iter().position(|field| field.name == name)?;
        Some(self.fields.swap_remove(at).value)
    }

    /// A class's own value for a field hides the one of a class above it.
    pub(super) fn set(&mut self, name: &str, value: Expr) {
        if !self.has(name) {
            self.fields.push(FieldAssignment {
                name: name.to_owned(),
                value,
            });
        }
    }
}

fn same_type(from: Option<&DartType>, to: Option<&DartType>) -> bool {
    match (from, to) {
        (Some(from), Some(to)) => dart_type_string(from) == dart_type_string(to),
        _ => true,
    }
}

const UNBOUND: &str = "a `super(...)` call whose arguments do not match the constructor above it";

impl<'a> Lowerer<'a> {
    /// What building `owner` with `args` gives its fields, those of the classes
    /// above it included: what its constructor sets, then the declared value of
    /// each field that one leaves out, then the same for the class above.
    pub(super) fn computed_fields(
        &mut self,
        owner: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Constructed> {
        let index = self.project?;
        let (_, class) = index.classes.get(owner)?;
        let chain = Chain::new(index, class, type_args);
        let mut built = Constructed::default();
        let ctor = class.unnamed_constructor();
        let given = self.bound_arguments(&chain, (class, ctor), args, &mut built, pos);
        let first = Running { class, ctor, given };
        self.run_constructors(&chain, first, &mut built, pos);
        Some(built)
    }

    /// The same for `owner`'s constructor `ctor` from inside its own function,
    /// where each parameter is a local.
    pub(super) fn computed_fields_within(
        &mut self,
        owner: &str,
        ctor: &DartCtor,
    ) -> Option<Constructed> {
        let index = self.project?;
        let (_, class) = index.classes.get(owner)?;
        if !index.super_constructor_computes(class, ctor.named.as_deref())
            && !index.declares_functions(class)
        {
            return None;
        }
        let chain = Chain::new(index, class, &[]);
        let mut built = Constructed::default();
        let given = ctor.params.iter().map(|param| FieldAssignment {
            name: param.name.clone(),
            value: Expr::Identifier(param.name.clone()),
        });
        let first = Running {
            class,
            ctor: constructor(class, ctor.named.as_deref()),
            given: given.collect(),
        };
        self.run_constructors(&chain, first, &mut built, ctor.pos);
        Some(built)
    }

    /// What the fields of `class` are declared with, run before anything its
    /// constructor computes, also for a field that the constructor sets.
    fn declared_values(
        &mut self,
        chain: &Chain<'a>,
        class: &'a DartClass,
        built: &mut Constructed,
        pos: Position,
    ) -> Vec<(&'a str, Expr)> {
        let mut declared = Vec::new();
        for field in &class.fields {
            let expected = chain.fields.get(&field.name);
            if let Some(value) = self.declared_value(class, field, expected, pos) {
                let value = self.capture_if_effectful(value, pos, &mut built.ran);
                declared.push((field.name.as_str(), value));
            }
        }
        declared
    }

    /// The call's own arguments, each under the name of its parameter.
    fn bound_arguments(
        &mut self,
        chain: &Chain<'a>,
        (class, ctor): (&'a DartClass, Option<&'a DartCtor>),
        args: &[DartArg],
        built: &mut Constructed,
        pos: Position,
    ) -> Vec<FieldAssignment> {
        let matched = match ctor {
            Some(ctor) => matched(ctor, args).map(|args| (ctor, args)),
            None if args.is_empty() => return Vec::new(),
            None => None,
        };
        let Some((ctor, args)) = matched else {
            drop(self.unlowered("arguments that do not match this constructor", pos));
            return Vec::new();
        };
        let mut given = Vec::new();
        for (param, arg) in args {
            let expected = chain.parameter_type(class, ctor, param);
            let value = self.lower_constructor_arg(&arg.value, expected.as_ref());
            given.push(FieldAssignment {
                name: param.name.clone(),
                value: self.capture_if_effectful(value, pos, &mut built.ran),
            });
        }
        given
    }

    /// Run `first` and every constructor above it.
    fn run_constructors(
        &mut self,
        chain: &Chain<'a>,
        first: Running<'a>,
        built: &mut Constructed,
        pos: Position,
    ) {
        let mut next = Some(first);
        while let Some(mut run) = next {
            let declared = self.declared_values(chain, run.class, built, pos);
            self.fill_defaults(chain, &mut run, pos);
            self.set_fields(chain, &run, built, pos);
            for (field, value) in declared {
                built.set(field, value);
            }
            next = self.call_super(chain, &run, built, pos);
        }
    }

    /// Give each optional parameter of `run` without an argument its default.
    /// A `super.x` without one leaves it to the constructor above.
    fn fill_defaults(&mut self, chain: &Chain<'a>, run: &mut Running<'a>, pos: Position) {
        let Some(ctor) = run.ctor else {
            return;
        };
        for param in &ctor.params {
            if run.given.iter().any(|given| given.name == param.name) {
                continue;
            }
            let ty = chain.parameter_type(run.class, ctor, param);
            let nullable = ty
                .as_ref()
                .is_none_or(|ty| matches!(ty, DartType::Nullable(_)));
            let absent =
                (nullable && param.formal != ParamFormal::Super).then_some(&DartExpr::Null);
            if let Some(default) = param.default.as_ref().or(absent) {
                let written = (Slot::Default(&param.name), default);
                let value = self.value_in(chain, run, written, ty.as_ref(), pos);
                run.given.push(FieldAssignment {
                    name: param.name.clone(),
                    value,
                });
            }
        }
    }

    fn set_fields(
        &mut self,
        chain: &Chain<'a>,
        run: &Running<'a>,
        built: &mut Constructed,
        pos: Position,
    ) {
        let Some(ctor) = run.ctor else {
            return;
        };
        for param in ctor.params.iter().filter(|param| param.initializes_field()) {
            let field = chain.fields.get(&param.name);
            if let Some(value) = self.passed_on(chain, run, param, field, pos) {
                built.set(&param.name, value);
            }
        }
        for (field, value) in ctor.initializers.iter().filter_map(field_initializer) {
            let written = (Slot::Field(field), value);
            let value = self.value_in(chain, run, written, chain.fields.get(field), pos);
            let value = self.capture_if_effectful(value, pos, &mut built.ran);
            built.set(field, value);
        }
    }

    /// The constructor above `run` with the arguments `run` gives it.
    fn call_super(
        &mut self,
        chain: &Chain<'a>,
        run: &Running<'a>,
        built: &mut Constructed,
        pos: Position,
    ) -> Option<Running<'a>> {
        let (class, ctor) = chain.index.super_constructor(run.class, run.ctor)?;
        let args = run.ctor.map_or(&[][..], super_arguments);
        let Some(called) = ctor else {
            if !args.is_empty() || !class.constructors.is_empty() {
                drop(self.unlowered(UNBOUND, pos));
            }
            return Some(Running {
                class,
                ctor,
                given: Vec::new(),
            });
        };
        if called.is_factory || called.redirect.is_some() || super::ctor_bodies::does_work(called) {
            drop(self.unlowered(
                "a body, factory or redirect in a constructor that `super` calls",
                pos,
            ));
            return None;
        }
        let Some(args) = matched(called, args) else {
            drop(self.unlowered(UNBOUND, pos));
            return None;
        };
        let mut given = Vec::new();
        for (at, (param, arg)) in args.into_iter().enumerate() {
            let expected = chain.parameter_type(class, called, param);
            let written = (Slot::Super(at), &arg.value);
            let value = self.value_in(chain, run, written, expected.as_ref(), pos);
            given.push(FieldAssignment {
                name: param.name.clone(),
                value: self.capture_if_effectful(value, pos, &mut built.ran),
            });
        }
        self.forward_formals(chain, run, (class, called), &mut given, pos);
        Some(Running { class, ctor, given })
    }

    /// Pass each `super.x` argument of `run` to the parameter `x` above it.
    fn forward_formals(
        &mut self,
        chain: &Chain<'a>,
        run: &Running<'a>,
        (class, called): (&'a DartClass, &'a DartCtor),
        given: &mut Vec<FieldAssignment>,
        pos: Position,
    ) {
        let Some(ctor) = run.ctor else {
            return;
        };
        for formal in ctor
            .params
            .iter()
            .filter(|param| param.formal == ParamFormal::Super)
        {
            let Some(param) = forwarded(ctor, formal, called) else {
                drop(self.unlowered(UNBOUND, pos));
                return;
            };
            let expected = chain.parameter_type(class, called, param);
            if let Some(value) = self.passed_on(chain, run, formal, expected.as_ref(), pos) {
                given.push(FieldAssignment {
                    name: param.name.clone(),
                    value,
                });
            }
        }
    }

    /// The argument `param` got, as a value of type `to`. One of that type goes
    /// on as it is, so a function keeps the effects of its own text.
    fn passed_on(
        &mut self,
        chain: &Chain<'a>,
        run: &Running<'a>,
        param: &DartParam,
        to: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        let given = run.given.iter().find(|given| given.name == param.name)?;
        let from = chain.parameter_type(run.class, run.ctor?, param);
        if same_type(from.as_ref(), to) {
            return Some(given.value.clone());
        }
        Some(self.computed_in(chain, run, &DartExpr::Ident(param.name.clone()), to, pos))
    }

    /// `value`, written at `slot` of the constructor `run`, as a value of type `to`.
    fn value_in(
        &mut self,
        chain: &Chain<'a>,
        run: &Running<'a>,
        (slot, value): (Slot<'_>, &DartExpr),
        to: Option<&DartType>,
        pos: Position,
    ) -> Expr {
        let params = run.ctor.map_or(&[][..], |ctor| ctor.params.as_slice());
        if let DartExpr::Ident(name) = value
            && let Some(param) = params.iter().find(|param| param.name == *name)
            && let Some(passed) = self.passed_on(chain, run, param, to, pos)
        {
            return passed;
        }
        self.value_function_call(run, slot, value)
            .unwrap_or_else(|| self.computed_in(chain, run, value, to, pos))
    }

    fn computed_in(
        &mut self,
        chain: &Chain<'a>,
        run: &Running<'a>,
        value: &DartExpr,
        to: Option<&DartType>,
        pos: Position,
    ) -> Expr {
        let params = chain.typed_parameters(run);
        self.constructor_value(&run.class.name, &params, (value, to), &run.given, pos)
    }
}
