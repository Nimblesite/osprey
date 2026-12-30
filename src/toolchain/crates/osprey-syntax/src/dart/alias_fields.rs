//! What the variables and fields of a Dart project may hold
//! ([FLAVOR-DART-LAZY-READS]), by the types they are declared with.
use super::alias_order::sccs;
use super::ast::{DartDecl, DartExpr, DartFile, DartFnBody, DartParam, DartType};
use super::collection_ops::Kind;
use super::hierarchy::ProjectIndex;
use super::lazy_code::declared;
use osprey_ast::fast_hash::FastMap;
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

/// The variables and fields that may hold a collection, which changes in place.
pub(super) fn collections(files: &[&DartFile]) -> Names {
    let may_hold = |ty: Option<&DartType>| {
        let name = ty.and_then(name_of);
        let any = ["dynamic", "Object", "Iterable"];
        name.is_none_or(|name| any.contains(&name.as_str())) || ty.and_then(Kind::of).is_some()
    };
    let decls = files.iter().flat_map(|file| &file.decls);
    let held = decls
        .flat_map(variables)
        .filter(|(_, ty, _)| may_hold(ty.as_ref()));
    held.map(|(name, ..)| name.clone()).collect()
}

pub(super) fn functions_kept(files: &[&DartFile], index: &ProjectIndex) -> Names {
    let decls = files.iter().flat_map(|file| &file.decls);
    let is_function = |ty: &Option<DartType>| match ty.as_ref().map(DartType::non_nullable) {
        Some(DartType::Function { .. }) => true,
        Some(DartType::Named { name, .. }) => index.typedefs.contains_key(name),
        _ => false,
    };
    let held = decls.flat_map(variables);
    let held = held.filter(|(_, ty, _)| is_function(ty));
    held.map(|(name, ..)| name.clone()).collect()
}

/// A variable or field: its name, its type and what it starts as.
pub(super) type Variable<'f> = (&'f String, &'f Option<DartType>, &'f Option<DartExpr>);

pub(super) fn variables(decl: &DartDecl) -> Vec<Variable<'_>> {
    match decl {
        DartDecl::Var(var) => vec![(&var.name, &var.ty, &var.init)],
        DartDecl::Class(class) => {
            let fields = class.fields.iter();
            fields
                .map(|field| (&field.name, &field.ty, &field.init))
                .collect()
        }
        _ => Vec::new(),
    }
}

pub(super) fn name_of(ty: &DartType) -> Option<String> {
    match ty.non_nullable() {
        DartType::Named { name, .. } => Some(name.clone()),
        _ => None,
    }
}

/// Those of the names `changed` that a function does not declare itself.
pub(super) fn changed_outside(changed: &Names, params: &[DartParam], body: &DartFnBody) -> Names {
    let mut own = names_of(params);
    if let DartFnBody::Block(stmts, _) = body {
        declared(stmts.iter(), &mut own);
    }
    changed - &own
}

pub(super) fn names_of(params: &[DartParam]) -> Names {
    params.iter().map(|param| param.name.clone()).collect()
}

/// `names`, and all that the `code` of each uses.
pub(super) fn reached(code: &BTreeMap<String, Names>, names: Names) -> Names {
    let mut left: Vec<String> = names.iter().cloned().collect();
    let mut found = names;
    while let Some(name) = left.pop() {
        for used in code.get(&name).into_iter().flatten() {
            if found.insert(used.clone()) {
                left.push(used.clone());
            }
        }
    }
    found
}

/// One target-set reachability layer over condensed SCCs.
#[derive(Default)]
struct Layer {
    items: Vec<String>,
    bits: Vec<u64>,
    words: usize,
}

/// Precomputed transitive reachability over a project's name graph
/// ([FLAVOR-DART-LAZY-READS], #973).
#[derive(Default)]
pub(super) struct Graph {
    ids: FastMap<String, usize>,
    unknown: Vec<bool>,
    functions: Layer,
    changing: Layer,
}

impl Graph {
    /// Condenses `code` into SCCs and propagates reachability to `unknown_name`,
    /// `functions`, and `changing` once.
    pub(super) fn build(
        code: &BTreeMap<String, Names>,
        functions: &Names,
        changing: &Names,
        unknown_name: &str,
    ) -> Self {
        let (names, node_of) = intern_nodes(code, functions, changing, unknown_name);
        let edges = build_edges(code, &node_of, names.len());
        let (ranks, groups) = sccs(&edges);
        let unknown = propagate_flag(&groups, &edges, &ranks, node_of.get(unknown_name).copied());
        let functions = build_layer(&groups, &edges, &ranks, functions, &node_of);
        let changing = build_layer(&groups, &edges, &ranks, changing, &node_of);
        Self {
            ids: map_sccs(&node_of, &ranks),
            unknown,
            functions,
            changing,
        }
    }

    pub(super) fn reaches_unknown(&self, names: &Names, unknown: &str) -> bool {
        names.contains(unknown)
            || names.iter().any(|name| {
                self.ids
                    .get(name)
                    .and_then(|&scc| self.unknown.get(scc))
                    .copied()
                    .unwrap_or(false)
            })
    }

    pub(super) fn functions_in(&self, names: &Names) -> Vec<&str> {
        self.collect_bits(names, &self.functions)
    }

    pub(super) fn changing_in(&self, names: &Names) -> Vec<&str> {
        self.collect_bits(names, &self.changing)
    }

    fn collect_bits<'a>(&'a self, names: &Names, layer: &'a Layer) -> Vec<&'a str> {
        if layer.words == 0 {
            return Vec::new();
        }
        let mut acc = vec![0_u64; layer.words];
        for scc in names.iter().filter_map(|name| self.ids.get(name).copied()) {
            or_row(&mut acc, &layer.bits, scc, layer.words);
        }
        decode_bits(&acc, &layer.items)
    }
}

fn or_row(acc: &mut [u64], bits: &[u64], scc: usize, words: usize) {
    let start = scc.saturating_mul(words);
    if let Some(row) = bits.get(start..start.saturating_add(words)) {
        for (dst, src) in acc.iter_mut().zip(row) {
            *dst |= *src;
        }
    }
}

fn map_sccs(node_of: &FastMap<String, usize>, ranks: &[usize]) -> FastMap<String, usize> {
    node_of
        .iter()
        .filter_map(|(name, &id)| Some((name.clone(), *ranks.get(id)?)))
        .collect()
}

fn build_layer(
    groups: &[Vec<usize>],
    edges: &[Vec<usize>],
    ranks: &[usize],
    targets: &Names,
    node_of: &FastMap<String, usize>,
) -> Layer {
    let (items, nodes) = indexed_nodes(targets, node_of);
    let (bits, words) = propagate_bits(groups, edges, ranks, &nodes);
    Layer { items, bits, words }
}

fn intern_nodes(
    code: &BTreeMap<String, Names>,
    functions: &Names,
    changing: &Names,
    unknown_name: &str,
) -> (Vec<String>, FastMap<String, usize>) {
    let (mut names, mut ids) = (Vec::new(), FastMap::default());
    let all = std::iter::once(unknown_name)
        .chain(code.keys().map(String::as_str))
        .chain(code.values().flat_map(|s| s.iter().map(String::as_str)))
        .chain(functions.iter().chain(changing).map(String::as_str));
    for name in all {
        intern_name(name, &mut names, &mut ids);
    }
    (names, ids)
}

fn intern_name(name: &str, names: &mut Vec<String>, ids: &mut FastMap<String, usize>) {
    if !ids.contains_key(name) {
        let id = names.len();
        names.push(name.to_owned());
        let _new = ids.insert(name.to_owned(), id);
    }
}

fn build_edges(
    code: &BTreeMap<String, Names>,
    node_of: &FastMap<String, usize>,
    count: usize,
) -> Vec<Vec<usize>> {
    let mut edges = vec![Vec::new(); count];
    for (src, targets) in code {
        let Some(&src_id) = node_of.get(src) else {
            continue;
        };
        if let Some(list) = edges.get_mut(src_id) {
            list.extend(targets.iter().filter_map(|dst| node_of.get(dst).copied()));
        }
    }
    edges
}

fn indexed_nodes(set: &Names, node_of: &FastMap<String, usize>) -> (Vec<String>, Vec<usize>) {
    let mut list = Vec::with_capacity(set.len());
    let mut nodes = Vec::with_capacity(set.len());
    for name in set {
        if let Some(&id) = node_of.get(name) {
            list.push(name.clone());
            nodes.push(id);
        }
    }
    (list, nodes)
}

fn propagate_flag(
    groups: &[Vec<usize>],
    edges: &[Vec<usize>],
    ranks: &[usize],
    target: Option<usize>,
) -> Vec<bool> {
    let mut flag = vec![false; groups.len()];
    if let Some(&scc) = target.and_then(|id| ranks.get(id)) {
        mark_scc(&mut flag, scc);
    }
    for (scc, group) in groups.iter().enumerate() {
        if group_hits(group, edges, ranks, &flag) {
            mark_scc(&mut flag, scc);
        }
    }
    flag
}

fn mark_scc(flag: &mut [bool], scc: usize) {
    if let Some(slot) = flag.get_mut(scc) {
        *slot = true;
    }
}

fn group_hits(group: &[usize], edges: &[Vec<usize>], ranks: &[usize], flag: &[bool]) -> bool {
    group.iter().any(|&node| {
        edges.get(node).into_iter().flatten().any(|&dst| {
            ranks
                .get(dst)
                .and_then(|&dep| flag.get(dep))
                .copied()
                .unwrap_or(false)
        })
    })
}

fn propagate_bits(
    groups: &[Vec<usize>],
    edges: &[Vec<usize>],
    ranks: &[usize],
    targets: &[usize],
) -> (Vec<u64>, usize) {
    let words = targets.len().div_ceil(64);
    let mut bits = seed_bits(groups.len(), ranks, targets, words);
    for (scc, group) in groups.iter().enumerate() {
        for &node in group {
            for &dst in edges.get(node).into_iter().flatten() {
                if let Some(&dep) = ranks.get(dst) {
                    or_scc(&mut bits, scc, dep, words);
                }
            }
        }
    }
    (bits, words)
}

fn seed_bits(group_count: usize, ranks: &[usize], targets: &[usize], words: usize) -> Vec<u64> {
    let mut bits = vec![0_u64; group_count.saturating_mul(words)];
    for (bit, &node) in targets.iter().enumerate() {
        if let Some(&scc) = ranks.get(node) {
            let slot = scc.saturating_mul(words).saturating_add(bit / 64);
            if let Some(word) = bits.get_mut(slot) {
                *word |= 1_u64 << (bit % 64);
            }
        }
    }
    bits
}

fn or_scc(bits: &mut [u64], dst_scc: usize, src_scc: usize, words: usize) {
    if src_scc >= dst_scc || words == 0 {
        return;
    }
    let dst_at = dst_scc.saturating_mul(words);
    let src_at = src_scc.saturating_mul(words);
    let Some((head, tail)) = bits.split_at_mut_checked(dst_at) else {
        return;
    };
    let (Some(src), Some(dst)) = (
        head.get(src_at..src_at.saturating_add(words)),
        tail.get_mut(..words),
    ) else {
        return;
    };
    for (d, s) in dst.iter_mut().zip(src) {
        *d |= *s;
    }
}

fn decode_bits<'a>(acc: &[u64], items: &'a [String]) -> Vec<&'a str> {
    let mut out = Vec::new();
    for (word_idx, &raw) in acc.iter().enumerate() {
        let mut word = raw;
        while word != 0 {
            let tz = usize::try_from(word.trailing_zeros()).unwrap_or(0);
            let index = word_idx.saturating_mul(64).saturating_add(tz);
            if let Some(name) = items.get(index) {
                out.push(name.as_str());
            }
            word &= word.wrapping_sub(1);
        }
    }
    out
}
