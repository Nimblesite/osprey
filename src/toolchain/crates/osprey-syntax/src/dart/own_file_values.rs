//! [FLAVOR-DART-SUPER-VALUES] A value written in a constructor of a class with
//! others above or below it is needed wherever such an object is built, often
//! in another file. One that reads a name of its own file, such as `_mark` in
//! `Base(String s) : name = s + _mark`, becomes a function of that file.
use super::ast::{
    DartArg, DartClass, DartCtor, DartExpr, DartField, DartInterpPart, DartParam, DartType,
};
use super::ctor_initializers::parameters_read;
use super::hierarchy::ProjectIndex;
use super::lower::{lower_type_params, Lowerer};
use super::super_chain::Chain;
use super::super_values::Running;
use osprey_ast::{Expr, Parameter, Position, Stmt, TypeExpr};

/// Where a constructor's value is written.
#[derive(Debug, Clone, Copy)]
pub(super) enum Slot<'a> {
    /// The default of a parameter.
    Default(&'a str),
    /// The initializer of a field.
    Field(&'a str),
    /// An argument of `super(…)`, by position in the list.
    Super(usize),
    /// The value a field is declared with.
    Declared(&'a str),
}

/// Whether `value` reads nothing but `params`, so it means the same anywhere.
fn stands_alone(value: &DartExpr, params: &[DartParam]) -> bool {
    let alone = |value: &DartExpr| stands_alone(value, params);
    match value {
        DartExpr::Int(_)
        | DartExpr::Float(_)
        | DartExpr::Bool(_)
        | DartExpr::Null
        | DartExpr::Str(_) => true,
        DartExpr::Ident(name) => params.iter().any(|param| param.name == *name),
        DartExpr::Interpolated(parts) => parts.iter().all(|part| match part {
            DartInterpPart::Text(_) => true,
            DartInterpPart::Expr(value) => alone(value),
        }),
        DartExpr::List(items, _, None) => items.iter().all(alone),
        DartExpr::Map(entries, _, None) => entries
            .iter()
            .all(|(key, value)| alone(key) && alone(value)),
        DartExpr::Unary { operand, .. }
        | DartExpr::Field {
            target: operand, ..
        }
        | DartExpr::NullCheck(operand, _) => alone(operand),
        DartExpr::Binary { left, right, .. }
        | DartExpr::Index {
            target: left,
            index: right,
            ..
        } => alone(left) && alone(right),
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => alone(cond) && alone(then_expr) && alone(else_expr),
        DartExpr::Call {
            callee,
            type_args,
            args,
            ..
        } => {
            matches!(callee.as_ref(), DartExpr::Field { target, .. } if alone(target))
                && type_args.is_empty()
                && args.iter().all(|arg: &DartArg| alone(&arg.value))
        }
        _ => false,
    }
}

impl ProjectIndex {
    /// Whether objects are built through `class`'s constructors from outside:
    /// it has a class above or below it.
    fn is_in_family(&self, class: &DartClass) -> bool {
        class.superclass.is_some()
            || class.is_abstract
            || class.is_sealed
            || self.subclass_ctors.contains_key(&class.name)
    }

    /// Whether `value` in a constructor of `class` is a function of the class's
    /// file. A function stays where the object is built, so its effects show.
    fn has_value_function(
        &self,
        class: &DartClass,
        params: &[DartParam],
        value: &DartExpr,
    ) -> bool {
        let is_static = |name: &str| {
            let mut fields = class.fields.iter();
            fields.any(|field| field.is_static && field.name == name)
        };
        match value {
            DartExpr::Lambda { .. } => false,
            DartExpr::Ident(name) => {
                let is_param = params.iter().any(|param| param.name == *name);
                !is_param && (is_static(name) || self.top_var_namespaces.contains_key(name))
            }
            value => !stands_alone(value, params),
        }
    }

    /// The value `field` of `class` is declared with, when it is a function of
    /// the class's file.
    fn declared_function<'f>(
        &self,
        class: &DartClass,
        field: &'f DartField,
    ) -> Option<&'f DartExpr> {
        let value = field.init.as_ref().filter(|_| !field.is_static)?;
        let builds_itself =
            self.mutable_classes.contains(&class.name) || super::state::state_base(class).is_some();
        (!builds_itself && self.has_value_function(class, &[], value)).then_some(value)
    }

    /// Whether building a `class` runs a value that a field is declared with.
    pub(super) fn declares_functions(&self, class: &DartClass) -> bool {
        let mut fields = class.fields.iter();
        fields.any(|field| self.declared_function(class, field).is_some())
    }
}

fn value_function(class: &DartClass, ctor: Option<&DartCtor>, slot: Slot<'_>) -> String {
    let at = match slot {
        Slot::Default(name) => format!("default_{name}"),
        Slot::Field(name) => format!("field_{name}"),
        Slot::Super(at) => format!("super_{at}"),
        Slot::Declared(name) => format!("declared_{name}"),
    };
    let named = ctor.and_then(|ctor| ctor.named.as_ref());
    let named = named.iter().map(|named| format!(".{named}"));
    format!("dartValue_{at}.{}{}", class.name, named.collect::<String>())
}

impl<'a> Lowerer<'a> {
    /// The call of the function that `value` at `slot` of `run` has, if any.
    pub(super) fn value_function_call(
        &mut self,
        run: &Running<'a>,
        slot: Slot<'_>,
        value: &DartExpr,
    ) -> Option<Expr> {
        let ctor = run.ctor?;
        let index = self.project?;
        if !index.is_in_family(run.class)
            || !index.has_value_function(run.class, &ctor.params, value)
        {
            return None;
        }
        let mut arguments = Vec::new();
        for param in parameters_read(&ctor.params, value) {
            let mut given = run.given.iter();
            arguments.push(given.find(|given| given.name == param.name)?.value.clone());
        }
        let name = value_function(run.class, Some(ctor), slot);
        self.record_member_import(&run.class.name, &name);
        Some(super::lower_forms::positional_call(&name, arguments))
    }

    /// The functions of the values in the constructors of `class`.
    pub(super) fn lower_value_functions(&mut self, class: &'a DartClass) -> Vec<Stmt> {
        let Some(index) = self.project else {
            return Vec::new();
        };
        let chain = Chain::within(index, class);
        let mut functions = self.lower_declared_functions(&chain, class);
        if !index.is_in_family(class) {
            return functions;
        }
        for ctor in class
            .constructors
            .iter()
            .filter(|ctor| !ctor.is_factory && ctor.redirect.is_none())
        {
            let run = Running {
                class,
                ctor: Some(ctor),
                given: Vec::new(),
            };
            for (slot, value, expected) in chain.written_values(class, ctor) {
                if index.has_value_function(class, &ctor.params, value) {
                    let params = chain.typed_parameters(&run);
                    let name = value_function(class, Some(ctor), slot);
                    functions.push(self.lower_value_function(
                        (class, name),
                        &params,
                        (value, expected),
                        ctor.pos,
                    ));
                }
            }
        }
        functions
    }

    fn lower_declared_functions(&mut self, chain: &Chain<'a>, class: &DartClass) -> Vec<Stmt> {
        let mut functions = Vec::new();
        for field in &class.fields {
            if let Some(value) = chain.index.declared_function(class, field) {
                let name = value_function(class, None, Slot::Declared(&field.name));
                let expected = chain.fields.get(&field.name).cloned();
                functions.push(self.lower_value_function(
                    (class, name),
                    &[],
                    (value, expected),
                    field.pos,
                ));
            }
        }
        functions
    }

    /// The value `field` of `class` is declared with.
    pub(super) fn declared_value(
        &mut self,
        class: &DartClass,
        field: &DartField,
        expected: Option<&DartType>,
        pos: Position,
    ) -> Option<Expr> {
        let value = field.init.as_ref().filter(|_| !field.is_static)?;
        let index = self.project?;
        if index.declared_function(class, field).is_none() {
            return Some(self.constructor_value(&class.name, &[], (value, expected), &[], pos));
        }
        let name = value_function(class, None, Slot::Declared(&field.name));
        self.record_member_import(&class.name, &name);
        Some(super::lower_forms::positional_call(&name, Vec::new()))
    }

    fn lower_value_function(
        &mut self,
        (class, name): (&DartClass, String),
        params: &[DartParam],
        (value, expected): (&DartExpr, Option<DartType>),
        pos: Position,
    ) -> Stmt {
        let read = parameters_read(params, value).into_iter();
        let parameters = read.map(|param| Parameter {
            name: param.name.clone(),
            ty: self.annotation(param.ty.as_ref()),
            inline_constraint: false,
        });
        Stmt::Function {
            name,
            type_params: lower_type_params(&class.type_params),
            parameters: parameters.collect(),
            return_type: self.annotation(expected.as_ref()),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: self.value_in_scope(params, (value, expected.as_ref())),
            doc: None,
            position: Some(pos),
        }
    }

    fn annotation(&self, ty: Option<&DartType>) -> Option<TypeExpr> {
        ty.map(|ty| super::synthetic_type(self.lower_type(ty)))
    }
}
