//! Code the compiler bundles into a program, such as the Dart flavor's
//! `dart_core` library, is the compiler's, not the user's: no lint reports it
//! ([TYPE-WARNINGS-BUNDLED], #664).

/// Whether `symbol`, mangled or written `a::b::c`, is declared in a namespace
/// the compiler bundles.
pub(crate) fn is_bundled(symbol: &str) -> bool {
    let source = osprey_ast::symbol::demangle(symbol).unwrap_or_else(|| symbol.to_owned());
    source
        .split_once("::")
        .is_some_and(|(namespace, _)| is_bundled_namespace(namespace))
}

/// Whether `namespace` is one the compiler bundles.
pub(crate) fn is_bundled_namespace(namespace: &str) -> bool {
    namespace == osprey_syntax::DART_BUNDLED_NAMESPACE
}
