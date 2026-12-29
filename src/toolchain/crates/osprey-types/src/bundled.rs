//! Code the compiler bundles into a program, such as the Dart flavor's
//! `dart_core` library, is the compiler's, not the user's: no lint reports it
//! ([TYPE-WARNINGS-BUNDLED], #664).
use osprey_ast::{Program, Stmt};
use osprey_syntax::Flavor;
use std::borrow::Cow;

/// Whether `symbol`, mangled or written `a::b::c`, is declared in a namespace
/// the compiler bundles.
#[must_use]
pub fn is_bundled(symbol: &str) -> bool {
    let source = osprey_ast::symbol::demangle(symbol).unwrap_or_else(|| symbol.to_owned());
    source
        .split_once("::")
        .is_some_and(|(namespace, _)| is_bundled_namespace(namespace))
}

/// Whether `namespace` is one the compiler bundles.
pub(crate) fn is_bundled_namespace(namespace: &str) -> bool {
    osprey_syntax::is_bundled_namespace(namespace)
}

/// Whether `statement` is the compiler's own: a bundled namespace, or a
/// declaration a flavor put at the top level under a bundled name.
pub(crate) fn is_bundled_statement(statement: &Stmt) -> bool {
    match statement {
        Stmt::Namespace { name, .. } => is_bundled_namespace(name.label()),
        Stmt::Function { name, .. }
        | Stmt::Type { name, .. }
        | Stmt::Effect { name, .. }
        | Stmt::Let { name, .. } => is_bundled(name),
        _ => false,
    }
}

/// `program` without what the compiler bundled into it. Clojure declares no
/// types and no effects, so those of a Clojure program are the runtime's.
pub(crate) fn own_code(program: &Program, flavor: Flavor) -> Cow<'_, Program> {
    let bundled = |statement: &Stmt| {
        let declares = matches!(statement, Stmt::Type { .. } | Stmt::Effect { .. });
        is_bundled_statement(statement) || (flavor == Flavor::Clojure && declares)
    };
    if !program.statements.iter().any(bundled) {
        return Cow::Borrowed(program);
    }
    let own = program
        .statements
        .iter()
        .filter(|statement| !bundled(statement));
    Cow::Owned(Program {
        statements: own.cloned().collect(),
        doc: program.doc.clone(),
    })
}
