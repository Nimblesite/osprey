//! Whether a call through a row-declared field can come back to itself, so
//! that it carries `div` ([EFFECTS-DIV-POSITIVITY]). The build writes the
//! search from `positivity.lean`, which says what it finds and why
//! ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]); this file collects the
//! declarations that it reads.
use crate::convert::{type_expr_to_type, type_name_to_type};
use crate::ty::Type;
use osprey_ast::{TypeExpr, TypeParam, TypeVariant};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};

mod rules {
    use crate::ty::Type;
    use std::collections::BTreeMap;
    include!(concat!(env!("OUT_DIR"), "/positivity.rs"));
}

/// The program's type declarations, as the search reads them.
#[derive(Default)]
pub(super) struct Positivity {
    /// Each declared type to the types its fields or alias write.
    written: BTreeMap<String, Vec<Type>>,
    /// Each declared type's type parameter names, in order.
    parameters: BTreeMap<String, Vec<String>>,
    /// Each constructor's declared type (`Roll` belongs to `Fix`).
    owners: BTreeMap<String, String>,
    /// The parameters that a declaration hands to a stored function, once
    /// every declaration is here.
    handed: OnceCell<Vec<rules::Place>>,
}

impl Positivity {
    pub(super) fn collect(
        &mut self,
        name: &str,
        parameters: &[TypeParam],
        variants: &[TypeVariant],
        alias: Option<&TypeExpr>,
    ) {
        let none = HashMap::new();
        let fields = variants.iter().flat_map(|variant| &variant.fields);
        let written = alias
            .map(|alias| type_expr_to_type(alias, &none))
            .into_iter()
            .chain(fields.map(|field| type_name_to_type(&field.ty, &none)));
        self.written
            .entry(name.to_owned())
            .or_default()
            .extend(written);
        let names = parameters.iter().map(|parameter| parameter.name.clone());
        drop(self.parameters.insert(name.to_owned(), names.collect()));
        for variant in variants {
            drop(self.owners.insert(variant.name.clone(), name.to_owned()));
        }
        drop(self.handed.take());
    }

    /// Whether a call through the field typed `ty` on `constructor` can come
    /// back to itself, with each type parameter standing for its argument at
    /// this instance (`bindings`).
    pub(super) fn negative(
        &self,
        constructor: &str,
        ty: &str,
        bindings: &HashMap<String, Type>,
    ) -> bool {
        let handed = self
            .handed
            .get_or_init(|| rules::handed_places(&self.written, &self.parameters));
        rules::call_knots(
            &self.written,
            &self.parameters,
            &self.owners,
            handed,
            constructor,
            &type_name_to_type(ty, bindings),
        )
    }
}
