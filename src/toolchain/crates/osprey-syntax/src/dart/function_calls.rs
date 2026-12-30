//! `f.call(x)` is `f(x)` where `f` is a function ([FLAVOR-DART-FUNCTION-CALL]).
//! The parser writes it so, for whatever looks at the program afterwards. A
//! program that has a `call` of its own keeps the member as it is written.
use super::ast::{DartDecl, DartExpr, DartFile, DartFn};
use super::library_parts::SyntaxFile;
use super::parser::Parser;
use super::private_names::Renames;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The method that every function has.
pub(super) const CALL: &str = "call";

/// What names a library is parsed with: `call` stands for itself where one of
/// `files` declares it, and for nothing otherwise.
pub(super) fn own_names(files: &[SyntaxFile]) -> Renames {
    let mut files = files.iter().flatten();
    let is_own = files.any(|(file, _)| declares_call(file));
    let own = is_own.then(|| (CALL.to_owned(), CALL.to_owned()));
    Rc::new(own.into_iter().collect::<BTreeMap<_, _>>())
}

/// `renames` with those of every library.
pub(super) fn with_own(renames: &Renames, own: &Renames) -> Renames {
    let all = renames.iter().chain(own.iter());
    Rc::new(
        all.map(|(name, as_is)| (name.clone(), as_is.clone()))
            .collect(),
    )
}

fn declares_call(file: &DartFile) -> bool {
    let named = |methods: &[DartFn]| methods.iter().any(|method| method.name == CALL);
    file.decls.iter().any(|decl| match decl {
        DartDecl::Class(class) => {
            named(&class.methods) || class.fields.iter().any(|field| field.name == CALL)
        }
        DartDecl::Enum { methods, .. } => named(methods),
        DartDecl::Extension(members) => members.iter().any(|entry| entry.member == CALL),
        DartDecl::Function(function) => function.name == CALL,
        DartDecl::Var(var) => var.name == CALL,
        _ => false,
    })
}

impl Parser {
    /// `target.field`, which is `target` for the `call` of a function.
    pub(super) fn member_of(&self, target: DartExpr, field: String) -> DartExpr {
        if field == CALL && !self.renames.contains_key(CALL) {
            return target;
        }
        DartExpr::Field {
            target: Box::new(target),
            field,
        }
    }
}
