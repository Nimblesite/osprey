//! The canonical prose metadata for every built-in — descriptions, parameter
//! docs, and examples — joined at render time to the authoritative type scheme
//! in [`crate::builtins`]. This is the single source the editor hover
//! ([`builtin_hover_markdown`]) and the `osprey --docs` reference generator both
//! render from, so hover and the website docs can never disagree.
//!
//! Types live in `builtins.rs`; prose lives in `builtin_docs_lang.rs` /
//! `builtin_docs_sys.rs`. They are joined by name, and the parity test below
//! fails the build if a built-in is registered without docs (or vice versa) or
//! if a doc's parameter count drifts from the function's real arity.

use crate::builtins::base_env;
use crate::ty::Type;
use std::fmt::Write as _;

/// One parameter's prose: its name and a one-line description. The parameter's
/// *type* is deliberately absent — it is read from the function's scheme so the
/// documented and actual types can never drift.
pub(crate) struct ParamDoc {
    pub name: &'static str,
    pub description: &'static str,
}

/// All prose for one built-in. Pairs by name with a scheme in `builtins.rs`.
pub(crate) struct BuiltinDoc {
    pub name: &'static str,
    pub summary: &'static str,
    pub params: &'static [ParamDoc],
    pub example: &'static str,
}

/// Every built-in's documentation, in category order, as one flat iterator over
/// the generated static tables.
fn builtin_docs() -> impl Iterator<Item = &'static BuiltinDoc> {
    use crate::builtin_docs_lang as lang;
    use crate::builtin_docs_sys as sys;
    [
        crate::builtin_docs_core::CORE,
        crate::builtin_docs_signals::SIGNALS,
        crate::builtin_docs_native::NATIVE,
        crate::builtin_docs_transport::TRANSPORT,
        lang::TESTING,
        lang::STRINGS,
        lang::FUNCTIONAL,
        lang::LISTS,
        lang::MAPS,
        crate::builtin_docs_gpu::GPU,
        sys::FILES,
        sys::HTTP,
        sys::JSON,
        sys::CONCURRENCY,
        sys::WEBSOCKET,
        sys::TERMINAL,
    ]
    .into_iter()
    .flatten()
}

/// One parameter as rendered for an editor or doc page: name, the type read
/// from the scheme, and the prose description.
#[derive(Debug, Clone)]
pub struct BuiltinParam {
    /// The parameter name.
    pub name: String,
    /// The parameter's rendered type, from the authoritative scheme.
    pub ty: String,
    /// The one-line prose description.
    pub description: String,
}

/// A built-in's full, render-ready documentation: prose joined to its real type
/// signature. Both the LSP hover and `osprey --docs` build their output here.
#[derive(Debug, Clone)]
pub struct BuiltinDocView {
    /// The built-in's name.
    pub name: String,
    /// The rendered call signature, e.g. `sleep(milliseconds: int) -> Unit`.
    pub signature: String,
    /// The one-line summary.
    pub summary: String,
    /// The parameters, in declaration order.
    pub params: Vec<BuiltinParam>,
    /// The rendered return type.
    pub return_type: String,
    /// A runnable example, or empty when none is documented.
    pub example: String,
}

/// The full documentation for `name`, or `None` when it is not a built-in.
#[must_use]
pub fn builtin_doc_view(name: &str) -> Option<BuiltinDocView> {
    let doc = builtin_docs().find(|d| d.name == name)?;
    let env = base_env();
    let scheme = env.get(name)?;
    let (param_types, ret) = split_fun(&scheme.ty);
    let params = join_params(name, doc.params, &param_types);
    let signature = render_signature(name, &params, &ret);
    Some(BuiltinDocView {
        name: name.to_string(),
        signature,
        summary: doc.summary.to_string(),
        params,
        return_type: ret.to_string(),
        example: doc.example.to_string(),
    })
}

/// Every documented built-in name, in byte order (matching the website index).
#[must_use]
pub fn builtin_names() -> Vec<String> {
    let mut names: Vec<String> = builtin_docs().map(|d| d.name.to_string()).collect();
    names.sort();
    names
}

/// Rich Markdown hover for a built-in: signature, summary, parameters, return
/// type, and example. `None` when `name` is not a built-in.
#[must_use]
pub fn builtin_hover_markdown(name: &str) -> Option<String> {
    let view = builtin_doc_view(name)?;
    let mut out = format!("```osprey\n{}\n```\n\n{}", view.signature, view.summary);
    append_params(&mut out, &view.params);
    write!(out, "\n\n**Returns** `{}`", view.return_type).unwrap_or_default();
    append_example(&mut out, &view.example);
    Some(out)
}

/// Split a function scheme into (param types, return type); a non-function is
/// treated as a nullary value that is its own return type.
fn split_fun(ty: &Type) -> (Vec<Type>, Type) {
    match ty {
        Type::Fun { params, ret } => (params.clone(), (**ret).clone()),
        other => (Vec::new(), other.clone()),
    }
}

fn join_params(name: &str, docs: &[ParamDoc], types: &[Type]) -> Vec<BuiltinParam> {
    docs.iter()
        .enumerate()
        .map(|(i, p)| BuiltinParam {
            name: p.name.to_string(),
            ty: crate::builtin_constraints::display_param_type(name, i)
                .or_else(|| types.get(i).map(Type::to_string))
                .unwrap_or_default(),
            description: p.description.to_string(),
        })
        .collect()
}

fn render_signature(name: &str, params: &[BuiltinParam], ret: &Type) -> String {
    let shown: Vec<String> = params
        .iter()
        .map(|p| format!("{}: {}", p.name, p.ty))
        .collect();
    format!("{name}({}) -> {ret}", shown.join(", "))
}

fn append_params(out: &mut String, params: &[BuiltinParam]) {
    if params.is_empty() {
        return;
    }
    out.push_str("\n\n**Parameters**");
    for p in params {
        write!(out, "\n- `{}` `{}` — {}", p.name, p.ty, p.description).unwrap_or_default();
    }
}

fn append_example(out: &mut String, example: &str) {
    if !example.is_empty() {
        write!(out, "\n\n**Example**\n```osprey\n{example}\n```").unwrap_or_default();
    }
}

/// Compiler intrinsics use the same argument labels as documentation.
pub(crate) fn parameter_names(name: &str) -> Option<Vec<String>> {
    builtin_docs().find(|doc| doc.name == name).map(|doc| {
        doc.params
            .iter()
            .map(|parameter| parameter.name.to_owned())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::shows;
    use std::collections::BTreeSet;

    #[test]
    fn documentation_examples_parse_in_default_flavor() {
        let broken: Vec<_> = builtin_docs()
            .filter_map(|doc| {
                let parsed = osprey_syntax::parse_program(doc.example);
                (!parsed.errors.is_empty()).then_some((doc.name, parsed.errors))
            })
            .collect();
        assert!(broken.is_empty(), "malformed builtin examples: {broken:?}");
    }

    #[test]
    fn documentation_examples_typecheck_in_default_flavor() {
        let broken: Vec<_> = builtin_docs()
            .filter_map(|doc| {
                let errors = crate::testutil::check(doc.example);
                (!errors.is_empty()).then_some((doc.name, errors))
            })
            .collect();
        assert!(broken.is_empty(), "invalid builtin examples: {broken:?}");
    }

    #[test]
    fn network_builtin_examples_use_allocated_test_ports() {
        for doc in builtin_docs() {
            for fixed in ["18896", "18898", "18899"] {
                assert!(
                    !doc.example.contains(fixed),
                    "{} still hardcodes loopback port {fixed}",
                    doc.name
                );
            }
            if doc.example.contains("httpCreateServer(")
                || doc.example.contains("websocketCreateServer(")
            {
                assert!(
                    doc.example.contains("testPort("),
                    "{} must read its loopback port via testPort [CI-TEST-PORTS]",
                    doc.name
                );
            }
        }
    }

    #[test]
    fn every_builtin_is_documented_with_matching_arity() {
        // The drift guard: the documented set and the registered scheme set must
        // be identical, and each doc's parameter count must equal its real arity.
        let env = base_env();
        let documented: BTreeSet<String> = builtin_docs().map(|d| d.name.to_string()).collect();
        let registered: BTreeSet<String> = env.bound_names().into_iter().collect();
        assert_eq!(
            documented, registered,
            "builtin docs and type schemes are out of sync"
        );
        for doc in builtin_docs() {
            let scheme = env.get(doc.name).expect("registered above");
            let (params, _) = split_fun(&scheme.ty);
            assert_eq!(
                doc.params.len(),
                params.len(),
                "{} documents {} params but its type has {}",
                doc.name,
                doc.params.len(),
                params.len()
            );
        }
    }

    #[test]
    fn hover_joins_prose_to_the_real_signature() {
        // `sleep`'s doc historically claimed `-> int`; the scheme says `-> Unit`,
        // and the rendered hover must follow the scheme, not the stale prose.
        let md = builtin_hover_markdown("sleep").expect("sleep is documented");
        shows(
            &md,
            &[
                "sleep(milliseconds: int) -> Unit",
                "Pauses execution",
                "**Parameters**",
                "**Returns** `Unit`",
                "**Example**",
            ],
        );
        assert!(builtin_hover_markdown("notARealBuiltin").is_none());
    }

    #[test]
    fn hover_shows_constrained_builtin_receiver_types() {
        let length = builtin_hover_markdown("length").expect("length is documented");
        shows(
            &length,
            &["length(s: string | List<T> | Map<string, V>) -> int"],
        );
        let print = builtin_hover_markdown("print").expect("print is documented");
        shows(&print, &["Result<printable, printable>"]);
    }

    #[test]
    fn zero_arg_builtin_omits_the_parameters_section() {
        let md = builtin_hover_markdown("input").expect("input is documented");
        crate::testkit::contents(&md, &["input() -> Option<string>"], &["**Parameters**"]);
    }
}
