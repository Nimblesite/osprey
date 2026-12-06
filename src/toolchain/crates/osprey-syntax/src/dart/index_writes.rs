//! [FLAVOR-DART-MUTABLE-INDEX] `field[k] op= v` on an object's map or list
//! field. The object's field is read once, updated at `k` with the same
//! update a local index write uses, and written back, so the object holds the
//! updated collection. A mutable-store class ([FLAVOR-DART-CLASSES]) reads and
//! writes through its accessors; a `State` class ([FLAVOR-DART-STATE]) through
//! its state effect's `read` and `write`.
use super::ast::DartExpr;
use super::lower::Lowerer;
use super::mutable_store::{accessor, GET, SET};
use osprey_ast::{Expr, FieldAssignment, Position, Stmt};

const INDEX_OWNER: &str = "__dart#index_owner";
const INDEX_COLLECTION: &str = "__dart#index_collection";
const STATE: &str = "__dart#index_state";

impl Lowerer<'_> {
    /// `field[k] op= v` on a mutable-store class's map or list field.
    pub(super) fn lower_mutable_index_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Index {
            target: recv,
            index,
            ..
        } = target
        else {
            return None;
        };
        let (owner_expr, field, class) = self.resolve_mutable_field_target(recv)?;
        let (_, declared) = self.project?.classes.get(&class)?;
        let ty = declared
            .fields
            .iter()
            .find(|f| f.name == field)?
            .ty
            .clone()?;
        let (kind, elem_ty) = self.index_kind(&ty)?;
        let (getter, setter) = (accessor(&class, GET, &field), accessor(&class, SET, &field));
        self.record_mutable_import(&class, &getter);
        self.record_mutable_import(&class, &setter);
        let owner = Expr::Identifier(INDEX_OWNER.to_owned());
        let read = Expr::MethodCall {
            target: Box::new(owner.clone()),
            method: getter,
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        };
        let updated = self.indexed_update(kind, INDEX_COLLECTION, index, op, value, elem_ty, pos);
        Some(Expr::Block {
            statements: vec![
                local(INDEX_OWNER, owner_expr, pos),
                local(INDEX_COLLECTION, read, pos),
            ],
            value: Some(Box::new(Expr::MethodCall {
                target: Box::new(owner),
                method: setter,
                arguments: vec![updated],
                named_arguments: Vec::new(),
            })),
            position: Some(pos),
        })
    }

    /// `field[k] op= v` on a field of the `State` class being lowered.
    pub(super) fn lower_state_index_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Index {
            target: recv,
            index,
            ..
        } = target
        else {
            return None;
        };
        let field = match recv.as_ref() {
            DartExpr::Ident(field) if !self.bindings.contains_key(field) => field,
            DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(n) if n == "this") => {
                field
            }
            _ => return None,
        };
        let effect = self.state_effect.clone()?;
        if !self.current_fields.contains(field) {
            return None;
        }
        let (kind, elem_ty) = self.index_kind(&self.field_types.get(field)?.clone())?;
        let state = Expr::Identifier(STATE.to_owned());
        let read_pos = self.next_perform_pos(pos);
        let read = super::state::perform_op(&effect, "read", Vec::new(), read_pos);
        let current = Expr::FieldAccess {
            target: Box::new(state),
            field: field.clone(),
        };
        let updated = self.indexed_update(kind, INDEX_COLLECTION, index, op, value, elem_ty, pos);
        let next = Expr::Update {
            record: STATE.to_owned(),
            fields: vec![FieldAssignment {
                name: field.clone(),
                value: updated,
            }],
        };
        let write_pos = self.next_perform_pos(pos);
        Some(Expr::Block {
            statements: vec![
                local(STATE, read, pos),
                local(INDEX_COLLECTION, current, pos),
            ],
            value: Some(Box::new(super::state::perform_op(
                &effect,
                "write",
                vec![next],
                write_pos,
            ))),
            position: Some(pos),
        })
    }
}

fn local(name: &str, value: Expr, pos: Position) -> Stmt {
    Stmt::Let {
        name: name.to_owned(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: Some(pos),
    }
}
