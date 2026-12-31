//! Which fields of a Dart project the scan has to follow
//! ([FLAVOR-DART-COLLECTION-ALIASES]). `node.widget` matters only when some
//! collection the program changes in place can be reached through it.
use super::alias_given::plain;
use super::alias_project::Project;
use super::alias_types::Value;
use super::ast::{DartDecl, DartExpr, DartField, DartFile, DartType, DartVar};
use osprey_ast::fast_hash::FastSet;
use std::collections::{BTreeMap, BTreeSet};

/// How deep the types of a field are read.
const TYPE_STEPS: u8 = 8;

type Classes<'p> = BTreeSet<&'p str>;

/// Fields and top-level variables, by name.
#[derive(Debug, Default)]
pub(super) struct Fields {
    /// Those that lead to nothing the program changes in place.
    pub(super) unfollowed: FastSet<String>,
    /// Those that never hold a collection.
    pub(super) objects: FastSet<String>,
}

impl<'p> Project<'p> {
    /// What the types of all fields say, when the program changes what the
    /// fields `grown` hold.
    pub(super) fn fields(&self, files: &[&'p DartFile], grown: &BTreeSet<&str>) -> Fields {
        let leading = self.leading_to(grown);
        let mut followed = BTreeSet::new();
        let mut collections = BTreeSet::new();
        let mut names = BTreeSet::new();
        for (name, ty, init) in self.declared(files) {
            let _new = names.insert(name);
            let kind = self.kind_of(ty, init);
            if matches!(kind, Value::Collection | Value::Unknown) {
                let _new = collections.insert(name);
            }
            let leads = match kind {
                Value::Plain => false,
                Value::Object(class) => leading.contains(class.as_str()),
                Value::Collection | Value::Unknown => true,
            };
            if leads || grown.contains(name) {
                let _new = followed.insert(name);
            }
        }
        let but = |some: &BTreeSet<&str>| {
            let rest = names.difference(some);
            rest.map(|name| (*name).to_owned()).collect()
        };
        Fields {
            unfollowed: but(&followed),
            objects: but(&collections),
        }
    }

    /// Each field and top-level variable: its name, type and first value.
    fn declared(
        &self,
        files: &[&'p DartFile],
    ) -> Vec<(&'p str, Option<&'p DartType>, Option<&'p DartExpr>)> {
        let fields = self
            .index
            .classes
            .values()
            .flat_map(|(_, class)| &class.fields);
        let fields =
            fields.map(|field| (field.name.as_str(), field.ty.as_ref(), field.init.as_ref()));
        let vars = files.iter().flat_map(|file| &file.decls);
        let vars = vars.filter_map(|decl| match decl {
            DartDecl::Var(DartVar { name, ty, init, .. }) => {
                Some((name.as_str(), ty.as_ref(), init.as_ref()))
            }
            _ => None,
        });
        fields.chain(vars).collect()
    }

    fn kind_of(&self, ty: Option<&DartType>, init: Option<&DartExpr>) -> Value {
        match (ty, init) {
            (Some(ty), _) => self.value_of_type(Some(ty)),
            (None, Some(DartExpr::Int(_) | DartExpr::Bool(_) | DartExpr::Str(_))) => Value::Plain,
            (None, Some(DartExpr::Call { callee, .. })) => match callee.as_ref() {
                DartExpr::Ident(class) if self.index.classes.contains_key(class) => {
                    Value::Object(class.clone())
                }
                _ => Value::Unknown,
            },
            _ => Value::Unknown,
        }
    }

    /// The classes an object of which leads to a field of `grown`.
    fn leading_to(&self, grown: &BTreeSet<&str>) -> Classes<'p> {
        let classes = &self.index.classes;
        // An object of a class may be one of any class under it, and has the
        // fields of those above it.
        let mut family: BTreeMap<&str, Classes<'p>> = BTreeMap::new();
        for class in classes.keys() {
            for above in self.kin(class) {
                if let Some((above, _)) = classes.get_key_value(&above) {
                    let _new = family.entry(above).or_default().insert(class);
                    let _new = family.entry(class).or_default().insert(above);
                }
            }
        }
        let held = classes.iter().map(|(name, (_, class))| {
            let own = class.fields.iter().filter(|field| !field.is_static);
            let types = own.map(|field| {
                let grown = grown.contains(field.name.as_str());
                (grown, self.types_in(field))
            });
            (name.as_str(), types.collect::<Vec<_>>())
        });
        let held: Vec<_> = held.collect();
        let mut leading: Classes<'p> = Classes::new();
        loop {
            let before = leading.len();
            for (name, types) in &held {
                let leads = |(grown, types): &(bool, Vec<String>)| {
                    *grown || types.iter().any(|ty| leading.contains(ty.as_str()))
                };
                if types.iter().any(leads) {
                    leading.extend(family.get(name).into_iter().flatten());
                }
            }
            if leading.len() == before {
                return leading;
            }
        }
    }

    /// The classes whose objects `field` may lead to, by its type.
    fn types_in(&self, field: &DartField) -> Vec<String> {
        let mut types = Vec::new();
        match (&field.ty, &field.init) {
            (Some(ty), _) => self.named_in(ty, TYPE_STEPS, &mut types),
            (None, init) => {
                if let Value::Object(class) = self.kind_of(None, init.as_ref()) {
                    types.push(class);
                }
            }
        }
        types
    }

    /// Adds the classes `ty` names, but for those of what a function takes.
    fn named_in(&self, ty: &DartType, steps: u8, types: &mut Vec<String>) {
        let Some(steps) = steps.checked_sub(1) else {
            return;
        };
        match ty.non_nullable() {
            DartType::Function { ret, .. } => self.named_in(ret, steps, types),
            DartType::Named { name, args, .. } => {
                if let Some((_, target)) = self.index.typedefs.get(name) {
                    self.named_in(target, steps, types);
                }
                types.push(name.clone());
                for arg in args {
                    self.named_in(arg, steps, types);
                }
            }
            DartType::Nullable(_) => {}
        }
    }
}

/// Whether `field`, as a cell is named, is one of `names`.
pub(super) fn is_in(names: &FastSet<String>, field: &str) -> bool {
    !names.is_empty() && names.contains(plain(field))
}
