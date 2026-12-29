//! [FLAVOR-DART-GENERIC-VTABLES] Reify closed tests on an open receiver at construction.
use super::ast::{DartArg, DartClass, DartExpr, DartField, DartType};
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::lower_runtime_type::{closed_avoiding, closed_subtype};
use osprey_ast::{Expr, Position};
use std::collections::BTreeMap;

impl ProjectIndex {
    pub(super) fn collect_receiver_witnesses(&mut self) {
        self.receiver_witnesses = self
            .subclass_ctors
            .iter()
            .filter(|(_, ctor)| ctor.generic_vtable)
            .filter_map(|(name, _)| {
                let (_, class) = self.classes.get(name)?;
                let witnesses = self.receiver_witness_targets(class);
                (!witnesses.is_empty()).then(|| (name.clone(), witnesses))
            })
            .collect();
    }

    fn receiver_witness_targets(&self, class: &DartClass) -> Vec<(String, DartType)> {
        let receiver = declared_instance(class);
        let mut targets = BTreeMap::new();
        for test in self
            .inherited_methods(&class.name)
            .into_iter()
            .flat_map(|m| m.receiver_tests)
        {
            if let Some((_, false)) = self.specialized_receiver_view(&receiver, &test)
                && let Some(key) = witness_key(&test)
            {
                drop(targets.insert(key, test));
            }
        }
        targets.into_iter().collect()
    }

    pub(super) fn receiver_witness_fields(&self, class: &DartClass) -> Vec<DartField> {
        self.receiver_witnesses
            .get(&class.name)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(slot, _)| DartField {
                is_static: false,
                is_final: true,
                is_late: false,
                name: witness_field(slot),
                ty: Some(named_type("bool", &[], class.pos)),
                init: None,
                pos: class.pos,
            })
            .collect()
    }
}

impl Lowerer<'_> {
    pub(super) fn receiver_witness_arguments(
        &mut self,
        name: &str,
        type_args: &[DartType],
        pos: Position,
    ) -> Vec<Expr> {
        let Some(index) = self.project else {
            return Vec::new();
        };
        let Some(targets) = index.receiver_witnesses.get(name) else {
            return Vec::new();
        };
        let actual = named_type(name, type_args, pos);
        let shadowed: Vec<_> = self.type_scope.iter().collect();
        if !closed_avoiding(index, &actual, &shadowed) {
            return vec![self.unlowered("construction without closed runtime type arguments", pos)];
        }
        targets
            .iter()
            .map(|(_, target)| {
                closed_subtype(index, &actual, target).map_or_else(
                    || self.unlowered("a runtime receiver type argument", pos),
                    Expr::Bool,
                )
            })
            .collect()
    }

    pub(super) fn receiver_witness_test(
        &self,
        receiver: &DartType,
        expected: &DartType,
    ) -> Option<Expr> {
        let DartType::Named { name, .. } = receiver else {
            return None;
        };
        let key = witness_key(expected)?;
        let targets = self.project?.receiver_witnesses.get(name)?;
        let slot = targets
            .binary_search_by(|(target, _)| target.cmp(&key))
            .ok()?;
        Some(Expr::FieldAccess {
            target: Box::new(Expr::Identifier("this".to_owned())),
            field: witness_field(slot),
        })
    }

    pub(super) fn contextual_witness_constructor(
        &mut self,
        value: &DartExpr,
        expected: &DartType,
    ) -> Option<Expr> {
        let DartExpr::Call {
            callee,
            type_args,
            args,
            pos,
        } = value
        else {
            return None;
        };
        let DartType::Named {
            name,
            args: contextual_args,
            ..
        } = expected
        else {
            return None;
        };
        if !type_args.is_empty() {
            return None;
        }
        match callee.as_ref() {
            DartExpr::Ident(constructor)
                if constructor == name && self.project?.receiver_witnesses.contains_key(name) =>
            {
                self.lower_subclass_ctor_call(name, contextual_args, args, *pos)
            }
            DartExpr::Field { target, .. } if matches!(target.as_ref(), DartExpr::Ident(owner) if owner == name) => {
                self.lower_witness_factory_call(callee, contextual_args, args, *pos)
            }
            _ => None,
        }
    }
}

fn named_type(name: &str, args: &[DartType], pos: Position) -> DartType {
    DartType::Named {
        name: name.to_owned(),
        args: args.to_vec(),
        pos,
    }
}

const WITNESS: &str = "__dart#receiverTest";

pub(super) fn witness_field(slot: usize) -> String {
    format!("{WITNESS}{slot}")
}

/// Whether `arg` hands on a runtime type test, and is no argument of the source.
pub(super) fn is_witness(arg: &DartArg) -> bool {
    let name = arg.name.as_ref();
    name.is_some_and(|name| name.starts_with(WITNESS))
}

pub(super) fn witness_key(ty: &DartType) -> Option<String> {
    match ty {
        DartType::Named { name, args, .. } if args.is_empty() => Some(name.clone()),
        DartType::Named { name, args, .. } => {
            let args = args.iter().map(witness_key).collect::<Option<Vec<_>>>()?;
            Some(format!("{name}<{}>", args.join(",")))
        }
        DartType::Nullable(inner) => Some(format!("{}?", witness_key(inner)?)),
        DartType::Function { .. } => None,
    }
}
