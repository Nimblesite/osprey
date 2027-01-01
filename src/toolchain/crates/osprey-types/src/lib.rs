//! Hindley-Milner type inference for Osprey, together with the built-in
//! function signatures and the match validation (exhaustiveness, auto-wrap)
//! the language requires.
//!
//! The pipeline is the textbook one: a [`ty::Type`] language, an index-addressed
//! union-find substitution ([`ctx::InferCtx`]), [`unify`](unify::unify)
//! with the Osprey-specific rules (`any`, bare-collection generics, structural
//! records, directional Result Success wrapping), let-polymorphism ([`env`]), and a two-pass
//! [`check::check_program`] driver over the AST.
//!
//! Public surface: [`check_program`] takes a parsed [`osprey_ast::Program`] and
//! returns the list of [`TypeError`]s (empty ⇒ well-typed);
//! [`redundant_annotation_sites_for`] returns the [`RedundantAnnotation`]s for annotations the
//! inferrer would have derived on its own ([TYPE-ANNOTATION-REDUNDANT]).

mod any_type;
#[cfg(test)]
mod any_type_tests;
mod applications;
#[cfg(test)]
mod applications_tests;
mod memory_safety;
pub use memory_safety::memory_safety_warnings;
pub(crate) use memory_safety::MEMORY_SAFETY_LINTS;
mod arithmetic;
mod binders;
mod select;
pub use arithmetic::fold_arithmetic;
mod builtin_constraints;
mod builtin_docs;
mod builtin_docs_core;
mod builtin_docs_gpu;
mod builtin_docs_lang;
mod builtin_docs_native;
mod builtin_docs_signals;
mod builtin_docs_sys;
mod builtin_docs_transport;
#[cfg(test)]
mod builtin_spec_tests;
mod builtin_type_names;
mod builtin_values;
mod builtins;
mod bundled;
mod callback;
#[cfg(test)]
mod callback_tests;
mod canonical;
mod capability_escape;
mod capability_escape_params;
mod check;
mod comparison;
mod convert;
mod ctx;
mod daemon_token;
#[cfg(test)]
mod deferred_arith_tests;
mod effect_rows;
#[cfg(test)]
mod effect_rows_closure_tests;
#[cfg(test)]
mod effect_rows_exports_tests;
#[cfg(test)]
mod effect_rows_expr_tests;
#[cfg(test)]
mod effect_rows_field_forwarding_tests;
#[cfg(test)]
mod effect_rows_field_tests;
#[cfg(test)]
mod effect_rows_handler_tests;
#[cfg(test)]
mod effect_rows_method_chain_tests;
#[cfg(test)]
mod effect_rows_provenance_tests;
#[cfg(test)]
mod effect_rows_tests;
#[cfg(test)]
mod effect_rows_transport_tests;
#[cfg(test)]
mod entry_position_tests;
mod env;
mod error;
mod expr;
mod fields;
#[cfg(test)]
mod generic_effects_tests;
#[cfg(test)]
mod generics_apply_ml_tests;
#[cfg(test)]
mod generics_apply_tests;
#[cfg(test)]
mod generics_decl_tests;
#[cfg(test)]
mod generics_variance_assign_tests;
#[cfg(test)]
mod generics_variance_builtin_tests;
#[cfg(test)]
mod generics_variance_shape_tests;
#[cfg(test)]
mod generics_variance_tests;
mod handler_scope;
mod info;
mod init_order;
mod late_slots;
#[cfg(test)]
mod late_slots_tests;
mod lint_level;
#[cfg(test)]
mod located_corpus_tests;
#[cfg(test)]
mod located_error_tests;
mod mentions;
mod methods;
mod multiplicity;
pub mod numeric;
mod pattern;
mod prelude;
pub use prelude::{is_prelude_line, PRELUDE_LINE_BASE};
mod redundant;
#[cfg(test)]
mod redundant_contract_tests;
mod redundant_sites;
mod redundant_slice;
#[cfg(test)]
mod redundant_stop_tests;
mod site_applications;
pub use site_applications::SiteApplications;
mod consecutive_print;
#[cfg(test)]
mod consecutive_print_tests;
#[cfg(test)]
mod lint_test_support;
mod matching;
#[cfg(test)]
mod redundant_corpus_tests;
#[cfg(test)]
mod redundant_tests;
#[cfg(test)]
mod redundant_window_tests;
mod repeated_literal;
#[cfg(test)]
mod repeated_literal_tests;
mod repeated_names;
#[cfg(test)]
mod reused_solve_tests;
#[cfg(test)]
mod site_applications_tests;
mod source_warnings;
mod staging;
mod structural_equals;
#[cfg(test)]
#[path = "../../testkit.rs"]
mod testkit;
#[cfg(test)]
mod testutil;
mod ty;
mod undocumented;
#[cfg(test)]
mod undocumented_tests;
mod unify;
#[cfg(test)]
mod unify_position_tests;
mod unused;
mod unused_private;
#[cfg(test)]
mod unused_private_tests;
#[cfg(test)]
mod unused_tests;
mod variance;

pub use any_type::mentions_any;
pub(crate) use any_type::{any_types, ANY_TYPE};
pub use builtin_constraints::is_gpu_scalar;
pub use builtin_docs::{
    builtin_doc_view, builtin_hover_markdown, builtin_names, BuiltinDocView, BuiltinParam,
};
pub use builtin_values::place_named;
pub use builtins::{
    arith_checked, builtin_callback_type, builtin_function_type, builtin_signature,
    c_callback_slot, list_read,
};
pub use bundled::is_bundled;
pub use callback::redundant_callbacks;
pub(crate) use callback::REDUNDANT_CALLBACK;
pub use check::Stop;
pub use check::{
    check_and_publish, check_program, effect_check_count, infer_program, CheckedProgram,
};
pub(crate) use consecutive_print::{consecutive_prints, CONSECUTIVE_PRINT};
pub use effect_rows::LibraryExports;
pub use error::TypeError;
pub use info::{
    CtorLayout, EffectRequirements, HandlerSite, Named, OpType, PerformSite, ProgramTypes,
};
pub use lint_level::{
    LintLevel, LintLevels, LINT_RULES, MODULE_DEEP_HIERARCHY, NAMESPACE_FOLDER_DRIFT,
    NAMESPACE_REVERSE_DOMAIN, STATE_BOUNDARY, UNUSED_IMPORT,
};
pub use matching::match_type;
pub use pattern::erased_type::{open_spellings, MOST_SPELLINGS};
pub use redundant::{
    redundant_annotation_sites_for, RedundantAnnotation, RedundantTarget, TypeWarning,
    REDUNDANT_ANNOTATION,
};
pub(crate) use repeated_literal::{repeated_literals, REPEATED_LITERAL};
pub use source_warnings::source_warnings;
pub use staging::{lower_static_checked, signal_dependencies};
pub use ty::{
    any_type_var, effect_instance_key, has_type_var, map_type_vars, names, render_with_holes,
    with_constraints, Type, VarId,
};
pub(crate) use undocumented::documentation_warnings;
pub use undocumented::{UNDOCUMENTED_EXPORT, UNEXAMPLED_EXPORT};
pub use unused::{checked_method_reads, unused_symbols_for, UnusedKind, UnusedSymbol};
pub(crate) use unused_private::{unused_privates, UNUSED_PRIVATE};
#[cfg(test)]
mod tests;
