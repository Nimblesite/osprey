//! [FLAVOR-DART-CONSTRUCTOR-BODY] A generative constructor's body runs after
//! its record is built. The call site builds the record exactly as for a
//! bodiless constructor, so a stored callback keeps the effects of the
//! function written there (#769). It then calls `C.dartBody(record)`, which
//! binds the fields, runs the body and answers `this` (#779). A mutable-store
//! class runs its body in its alloc function instead.
use super::ast::{DartClass, DartCtor, DartFnBody, ParamFormal};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, FieldAssignment, Parameter, Position, Stmt};

/// What the frontend refuses instead of building an object whose constructor's
/// body never ran.
const DROPPED_BODY: &str =
    "a constructor body in a generic class, or with a parameter that is not `this.field`,";

/// The parameter holding the record the call site built.
const RECORD: &str = "__dart#record";

/// Whether `ctor`'s body runs on the record its call site builds: a
/// generative constructor of a plain class whose parameters all initialize
/// fields, so the body reads nothing the record does not hold.
pub(super) fn runs_on_record(index: &ProjectIndex, class: &DartClass, ctor: &DartCtor) -> bool {
    ctor.body.is_some()
        && !ctor.is_factory
        && ctor.redirect.is_none()
        && !class.is_abstract
        && !class.is_sealed
        && class.type_params.is_empty()
        && !index.mutable_classes.contains(&class.name)
        && ctor.params.iter().all(|p| p.formal == ParamFormal::This)
}

/// Whether `ctor` gets a `C.dartBody*` function: its body runs on the record,
/// and its call site builds that record (always so for the unnamed one).
pub(super) fn has_body_fn(index: &ProjectIndex, class: &DartClass, ctor: &DartCtor) -> bool {
    runs_on_record(index, class, ctor)
        && (ctor.named.is_none() || super::lower_init::builds_record_at_call(index, class, ctor))
}

/// `C.dartBody` for the unnamed constructor, `C.dartBody_named` for `C.named`.
pub(super) fn body_fn_name(class: &str, ctor: &DartCtor) -> String {
    ctor.named.as_ref().map_or_else(
        || format!("{class}.dartBody"),
        |named| format!("{class}.dartBody_{named}"),
    )
}

/// Whether `ctor` has a body that is not `{}`.
pub(super) fn does_work(ctor: &DartCtor) -> bool {
    ctor.body.as_ref().is_some_and(
        |body| !matches!(body, DartFnBody::Block(statements, _) if statements.is_empty()),
    )
}

impl Lowerer<'_> {
    /// `record` passed through the body of `owner`'s constructor `named`
    /// (`None`: the unnamed one) when that body runs on the built record.
    pub(super) fn run_constructor_body(
        &mut self,
        owner: &str,
        named: Option<&str>,
        record: Expr,
    ) -> Expr {
        let Some(index) = self.project else {
            return record;
        };
        let Some((_, class)) = index.classes.get(owner) else {
            return record;
        };
        let Some(ctor) = class
            .constructors
            .iter()
            .find(|ctor| ctor.named.as_deref() == named)
        else {
            return record;
        };
        if !has_body_fn(index, class, ctor) {
            return record;
        }
        let name = body_fn_name(owner, ctor);
        self.record_member_import(owner, &name);
        positional_call(&name, vec![record])
    }

    /// Refuse to build a record at `pos` when `owner`'s unnamed constructor has
    /// a body that nothing would run (#875).
    pub(super) fn refuse_dropped_body(&mut self, owner: &str, pos: Position) -> Option<Expr> {
        let index = self.project?;
        let (_, class) = index.classes.get(owner)?;
        let ctor = class.unnamed_constructor()?;
        let dropped = does_work(ctor) && !has_body_fn(index, class, ctor);
        dropped.then(|| self.unlowered(DROPPED_BODY, pos))
    }

    /// The same for a class whose objects `C_new` builds: it runs no body.
    pub(super) fn refuse_subclass_body(&mut self, owner: &str, pos: Position) -> Option<Expr> {
        let (_, class) = self.project?.classes.get(owner)?;
        class
            .unnamed_constructor()
            .is_some_and(does_work)
            .then(|| self.unlowered("a constructor body in a class with another above it", pos))
    }

    /// One `C.dartBody*` function per constructor of `class` whose body runs
    /// on the record its call site built.
    pub(super) fn lower_constructor_bodies(&mut self, class: &DartClass) -> Vec<Stmt> {
        let Some(index) = self.project else {
            return Vec::new();
        };
        class
            .constructors
            .iter()
            .filter(|ctor| has_body_fn(index, class, ctor))
            .filter_map(|ctor| self.constructor_body_fn(class, ctor))
            .collect()
    }

    fn constructor_body_fn(&mut self, class: &DartClass, ctor: &DartCtor) -> Option<Stmt> {
        let body = ctor.body.as_ref()?;
        let fields: Vec<_> = self
            .project
            .map_or_else(Vec::new, |p| p.inherited_fields(&class.name));
        let mut assignments: Vec<FieldAssignment> = fields
            .iter()
            .map(|field| FieldAssignment {
                name: field.name.clone(),
                value: super::lower_forms::field_access_ident(RECORD, &field.name),
            })
            .collect();
        assignments.extend(self.runtime_tag_assignment(&class.name));
        let value = self.lower_plain_ctor_with_body(class, ctor, &assignments, &fields, body);
        Some(Stmt::Function {
            name: body_fn_name(&class.name, ctor),
            type_params: Vec::new(),
            parameters: vec![Parameter {
                name: RECORD.to_owned(),
                ty: Some(super::synthetic_named(&class.name)),
                inline_constraint: false,
            }],
            return_type: Some(super::synthetic_named(&class.name)),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: value,
            doc: None,
            position: Some(ctor.pos),
        })
    }
}
