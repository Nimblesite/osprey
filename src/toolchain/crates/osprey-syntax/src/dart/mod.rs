//! Dart 3 syntax tree → canonical Osprey AST, with no Dart VM.
use crate::{Flavor, Parsed};
use osprey_ast::Program;
use std::rc::Rc;

mod alias_again;
mod alias_apart;
mod alias_caches;
mod alias_calls;
mod alias_cells;
mod alias_comers;
mod alias_doing;
mod alias_elsewhere;
mod alias_ends;
mod alias_events;
mod alias_flow;
mod alias_followed;
mod alias_frames;
mod alias_functions;
mod alias_given;
mod alias_heap;
mod alias_imports;
mod alias_items;
mod alias_kinds;
mod alias_later;
mod alias_lazy;
mod alias_lazy_reads;
mod alias_library;
mod alias_literals;
mod alias_members;
mod alias_memo;
mod alias_missed;
mod alias_named;
mod alias_narrow;
mod alias_near;
mod alias_operands;
mod alias_order;
mod alias_outliving;
mod alias_patterns;
mod alias_project;
mod alias_replays;
mod alias_resizes;
mod alias_roles;
mod alias_scan;
mod alias_seen;
mod alias_sets;
mod alias_summaries;
mod alias_sweep;
mod alias_telling;
mod alias_things;
mod alias_throw;
mod alias_told;
mod alias_types;
mod alias_values;
mod alias_walks;
mod alias_wording;
#[cfg(test)]
mod alias_work;
mod argument_order;
mod assign_hoist;
mod ast;
mod barrels;
mod branch_effects;
mod built;
mod cells;
mod chosen;
mod collection_aliases;
mod collection_lists;
mod collection_made;
mod collection_maps;
mod collection_ops;
mod collection_place;
mod collection_sets;
mod collection_writes;
mod constants;
mod core_classes;
mod core_errors;
mod core_lib;
mod core_methods;
mod core_refusals;
mod core_strings;
mod ctor_bodies;
mod ctor_initializers;
mod dart_math;
mod definite_assignment;
mod docs;
mod enum_fields;
mod equality;
mod equality_overrides;
mod error_factories;
mod extensions;
mod faults;
mod field_rows;
mod fresh_cascade;
mod function_calls;
mod generic_hierarchy;
mod generic_methods;
mod hierarchy;
mod hierarchy_lower;
mod imperative;
mod inherit_concrete;
mod lexer;
mod lexer_text;
pub(crate) mod library;
mod module_types;
mod modulo;
mod numbers;

/// The namespace of the `dart:core` library the compiler bundles into every
/// Dart program. Its code is the compiler's, so no lint reports it to the user.
pub(crate) const BUNDLED_NAMESPACE: &str = "dart_core";

/// Mark a type annotation synthesized by Dart lowering so redundant-annotation
/// lints never judge annotations the user did not write ([TYPE-WARNINGS-BUNDLED], #687).
pub(super) fn synthetic_type(mut ty: osprey_ast::TypeExpr) -> osprey_ast::TypeExpr {
    ty.position = Some(osprey_ast::Position { line: 0, column: 0 });
    ty
}

/// A named [`TypeExpr`](osprey_ast::TypeExpr) synthesized by Dart lowering.
pub(super) fn synthetic_named(name: impl Into<String>) -> osprey_ast::TypeExpr {
    synthetic_type(osprey_ast::TypeExpr::named(name))
}
mod alias_fields;
mod alias_implied;
mod alias_keys;
mod alias_texts;
mod finally_lower;
mod forwarding_factory;
mod function_values;
mod implied_calls;
mod iterables;
mod kept_cells;
mod lambda_answers;
mod late_fields;
mod late_locals;
mod late_members;
mod lazy_cells;
mod lazy_code;
mod library_parts;
mod local_cells;
mod local_slots;
mod lone_abstract;
mod loop_lower;
mod lost_writes;
mod lower;
mod lower_context;
mod lower_enum;
mod lower_erased_test;
mod lower_expr;
mod lower_factory;
mod lower_forms;
mod lower_init;
mod lower_runtime_type;
mod map_keys;
mod member_slots;
mod mirrored_locals;
mod mutable_store;
mod nullable;
mod open_fallbacks;
mod operand_order;
mod operator_calls;
mod operators;
mod ordering;
mod own_file_values;
mod parser;
mod parser_decl;
mod parser_expr;
mod parser_member;
mod parser_ops;
mod parser_pattern;
mod parser_stmt;
mod pending;
mod placed_arguments;
mod plain_methods;
mod private_names;
mod reachability;
mod receiver_witness;
mod record_patterns;
mod running_getters;
mod runtime_tag;
mod sealed;
mod show;
mod show_instance;
mod state;
mod state_cells;
mod static_cells;
mod stdlib_methods;
mod subclass_calls;
mod super_calls;
mod super_chain;
mod super_params;
mod super_values;
mod tested_types;
mod thrown;
mod token;
mod try_cells;
mod try_lower;
mod uncaught;
mod whole_statics;
mod write_order;
mod written_params;

pub(crate) fn parse(source: &str) -> Parsed {
    parse_alone(source, true)
}

/// Parses one file by itself, `shared` to look for collections with two names
/// in it. The parse of its project does that with all types known.
pub(crate) fn parse_alone(source: &str, shared: bool) -> Parsed {
    parse_sources(&[(source, None)], None, shared)
        .files
        .into_iter()
        .next()
        .unwrap_or(Parsed {
            program: Program::default(),
            errors: Vec::new(),
            flavor: Flavor::Dart,
        })
}

/// Parsed Dart programs and the logical source text of libraries with parts.
#[derive(Debug)]
pub struct DartLibraryBatch {
    /// One result for each input file.
    pub files: Vec<Parsed>,
    /// Logical owner source text, indexed by the owner input's position.
    pub joined: std::collections::BTreeMap<usize, String>,
    /// What an entry of another flavor, and its `dartRun` boundaries, run
    /// under.
    pub entry_handlers: EntryHandlers,
}

pub use mutable_store::EntryHandlers;

/// Lower Dart libraries and return the joined source text for library owners.
/// `entry_namespace` is the namespace the project gives a source that names
/// none, so a library can name what such a source declares.
#[must_use]
pub fn parse_dart_library_batch(
    sources: &library_parts::SourceInputs<'_>,
    entry_namespace: Option<&str>,
) -> DartLibraryBatch {
    parse_sources(sources, entry_namespace, true)
}

/// [`parse_dart_library_batch`] for a list of the tests in it, which nobody
/// runs: which names share a collection ([FLAVOR-DART-COLLECTION-ALIASES]) is
/// not asked, so the programs are fit for no build ([TESTING-LIST], #1034).
#[must_use]
pub fn outline_dart_library_batch(
    sources: &library_parts::SourceInputs<'_>,
    entry_namespace: Option<&str>,
) -> DartLibraryBatch {
    parse_sources(sources, entry_namespace, false)
}

/// What a file was lowered to, with the `errors` from before that.
fn parsed(output: Option<lower::LowerOutput>, mut errors: Vec<crate::SyntaxError>) -> Parsed {
    let program = output.map_or_else(Program::default, |output| {
        errors.extend(output.errors);
        output.program
    });
    Parsed {
        program,
        errors,
        flavor: Flavor::Dart,
    }
}

fn parse_sources(
    sources: &library_parts::SourceInputs<'_>,
    entry_namespace: Option<&str>,
    shared: bool,
) -> DartLibraryBatch {
    let mut parsed_files = Vec::with_capacity(sources.len());
    let mut pre_errors: Vec<Vec<crate::SyntaxError>> = Vec::with_capacity(sources.len());
    for (source, _) in sources {
        let (file, errors) = parse_source(source, private_names::Renames::default());
        parsed_files.push(file);
        pre_errors.push(errors);
    }
    let kept = function_calls::own_names(&parsed_files);
    if !kept.is_empty() {
        for (file, (source, _)) in parsed_files.iter_mut().zip(sources) {
            (*file, _) = parse_source(source, Rc::clone(&kept));
        }
    }
    let groups = library_parts::collect_parts(sources, &parsed_files, &mut pre_errors);
    let joined = join_parts(sources, &groups, &kept, &mut parsed_files, &mut pre_errors);
    let mut all_libraries: Vec<_> = sources.iter().map(|(_, library)| *library).collect();
    for (at, renames) in private_names::kept_apart(&parsed_files, &all_libraries) {
        let own = sources.get(at).map(|(source, _)| *source);
        let text = joined.get(&at).map(String::as_str).or(own);
        if let (Some(text), Some(file)) = (text, parsed_files.get_mut(at)) {
            (*file, _) = parse_source(text, function_calls::with_own(&renames, &kept));
        }
    }
    reachability::prune(&mut parsed_files, &all_libraries);
    let mut sources = sources.to_vec();
    let has_core_classes = core_classes::add_core_classes(&mut parsed_files);
    if has_core_classes {
        pre_errors.push(Vec::new());
        sources.push(("", None));
        all_libraries.push(None);
    }
    core_errors::errors_as_interfaces(&mut parsed_files);
    late_members::settle(&mut parsed_files, &mut pre_errors);
    equality_overrides::settle(&mut parsed_files);
    inherit_concrete::copy_inherited_members(&mut parsed_files);
    let (index, outputs) = lower_with_slots(&mut parsed_files, &all_libraries, shared);
    let throws = outputs.iter().flatten().any(|output| output.throws);
    let lowered = outputs.into_iter().zip(pre_errors);
    let mut lowered: Vec<_> = lowered.map(|(file, errors)| parsed(file, errors)).collect();
    library_parts::remap_diagnostics(&groups, &sources, &mut lowered);
    let runners = mutable_store::install_store_handlers(&mut lowered, &sources, &index);
    // A closed function-field row needs a runtime effect to name: `![]`
    // would refuse a stored function that prints, and no row leaves a call
    // through the field untracked (#711, #763).
    if throws || field_rows::declares_closed_rows(&lowered) {
        uncaught::install_throw_effect(&mut lowered, &sources);
    }
    if has_core_classes {
        core_classes::fold_into_first(&mut lowered);
    }
    core_classes::install_core_lib(&mut lowered);
    field_rows::populate_batch_effects(&mut lowered, entry_namespace);
    DartLibraryBatch {
        files: lowered,
        joined,
        entry_handlers: EntryHandlers::new(runners),
    }
}

/// Lower every file, again for as long as one finds a local that lives in a
/// slot object of a type no class holds yet ([FLAVOR-DART-LOCAL-SLOTS]).
fn lower_with_slots(
    files: &mut [library_parts::SyntaxFile],
    libraries: &[Option<library::DartLibrary<'_>>],
    shared: bool,
) -> (hierarchy::ProjectIndex, Vec<Option<lower::LowerOutput>>) {
    let mut aliases = None;
    loop {
        let mut index = build_index(files, libraries);
        if whole_statics::settle(files, &index.mutable_statics) {
            index = build_index(files, libraries);
        }
        if shared {
            // The slot classes a further turn adds are no part of the program,
            // so who holds which collection stays the same.
            let known: &collection_aliases::Aliases =
                aliases.get_or_insert_with(|| aliases_of(files, &index));
            index.aliases = known.clone();
        }
        let mut outputs = lower_files(files, libraries, &index);
        // A family's generic method gets a slot per type-argument tuple its call
        // sites fix, so the project is lowered once to find them before it is
        // lowered for output ([FLAVOR-DART-GENERIC-VTABLE-METHODS]).
        if index.has_generic_vtable_methods() {
            outputs = lower_files(files, libraries, &index);
        }
        if !local_slots::add_slot_classes(files, &mut outputs) {
            return (index, outputs);
        }
    }
}

fn build_index(
    files: &[library_parts::SyntaxFile],
    libraries: &[Option<library::DartLibrary<'_>>],
) -> hierarchy::ProjectIndex {
    let (valid, libraries): (Vec<_>, Vec<_>) = files
        .iter()
        .zip(libraries)
        .filter_map(|(file, library)| {
            let (file, comments) = file.as_ref()?;
            Some(((file, comments.as_slice()), *library))
        })
        .unzip();
    hierarchy::ProjectIndex::build(&valid, &libraries)
}

/// Who holds each collection of the project ([FLAVOR-DART-COLLECTION-ALIASES]).
fn aliases_of(
    files: &[library_parts::SyntaxFile],
    index: &hierarchy::ProjectIndex,
) -> collection_aliases::Aliases {
    let valid = files.iter().filter_map(|file| Some(&file.as_ref()?.0));
    collection_aliases::Aliases::of(&valid.collect::<Vec<_>>(), index)
}

fn lower_files(
    files: &[library_parts::SyntaxFile],
    libraries: &[Option<library::DartLibrary<'_>>],
    index: &hierarchy::ProjectIndex,
) -> Vec<Option<lower::LowerOutput>> {
    files
        .iter()
        .zip(libraries)
        .map(|(file, library)| {
            let (file, comments) = file.as_ref()?;
            Some(lower::lower_with_index(
                file,
                comments,
                Some(index),
                *library,
            ))
        })
        .collect()
}

fn parse_source(
    source: &str,
    renames: private_names::Renames,
) -> (library_parts::SyntaxFile, Vec<crate::SyntaxError>) {
    if let Some(position) = exceeds_nesting(source) {
        return (None, vec![crate::nesting_error(position)]);
    }
    let lexed = lexer::lex(source);
    let mut errors = lexed.errors;
    let parsed = parser::parse_tokens(lexed.tokens, renames);
    errors.extend(parsed.errors);
    (
        errors.is_empty().then_some((parsed.file, lexed.comments)),
        errors,
    )
}

fn join_parts(
    sources: &library_parts::SourceInputs<'_>,
    groups: &library_parts::PartGroups,
    own: &private_names::Renames,
    files: &mut [library_parts::SyntaxFile],
    errors: &mut [Vec<crate::SyntaxError>],
) -> std::collections::BTreeMap<usize, String> {
    let mut joined = std::collections::BTreeMap::new();
    for (&owner, parts) in groups {
        let Some((source, _)) = sources.get(owner) else {
            continue;
        };
        let text = with_parts(source, parts, sources, files);
        let (file, diagnostics) = parse_source(&text, Rc::clone(own));
        if let (Some(slot), Some(owner_errors)) = (files.get_mut(owner), errors.get_mut(owner)) {
            *slot = file;
            owner_errors.extend(diagnostics);
        }
        drop(joined.insert(owner, text));
    }
    joined
}

/// `source` followed by its `parts`, which are no files of their own any more.
fn with_parts(
    source: &str,
    parts: &[usize],
    sources: &library_parts::SourceInputs<'_>,
    files: &mut [library_parts::SyntaxFile],
) -> String {
    let mut text = source.to_owned();
    for &part in parts {
        if let (Some((source, _)), Some(file)) = (sources.get(part), files.get_mut(part)) {
            text.push('\n');
            text.push_str(source);
            *file = None;
        }
    }
    text
}

fn exceeds_nesting(source: &str) -> Option<osprey_ast::Position> {
    let mut depth: usize = 0;
    let mut line: u32 = 1;
    let mut col: u32 = 0;
    for byte in source.bytes() {
        match byte {
            b'\n' => {
                line = line.saturating_add(1);
                col = 0;
                continue;
            }
            b'(' | b'{' | b'[' => {
                depth += 1;
                if depth > crate::MAX_SYNTAX_DEPTH {
                    return Some(osprey_ast::Position { line, column: col });
                }
            }
            b')' | b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        col = col.saturating_add(1);
    }
    None
}
