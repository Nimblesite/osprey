//! The part of a program one annotation proof has to infer (#467)
//! [TYPE-ANNOTATION-REDUNDANT].
//!
//! Erasing an annotation can only change the declarations it sits in and
//! what they reach, so a proof infers those and every type, effect, import
//! and module declaration, not the whole program. The cut is only an
//! optimisation: a caller uses it only when the cut program, annotations
//! intact, publishes exactly the whole program's types for everything it
//! keeps, and otherwise proves against the whole program.

use std::collections::{BTreeSet, HashMap, HashSet};

use osprey_ast::{Program, Stmt};

/// A declaration a proof can drop, addressed by its path through namespaces.
struct Unit {
    path: Vec<usize>,
    reads: BTreeSet<String>,
}

/// Which declarations each annotation slot needs.
pub(super) struct Slicer {
    units: Vec<Unit>,
    /// The unit each annotation slot sits in, in `sites` order; `None` for a
    /// slot in a declaration every cut keeps.
    slot_unit: Vec<Option<usize>>,
    by_name: HashMap<String, Vec<usize>>,
    /// What the declarations every cut keeps read.
    kept_reads: BTreeSet<String>,
    /// Precomputed retained header positions for [`crate::redundant_sites`].
    retained: HashSet<(u32, u32)>,
    /// Exact `[start, end)` annotation slot range for every leaf statement path.
    slot_ranges: HashMap<Vec<usize>, (usize, usize)>,
    next_slot: usize,
    edges: std::sync::OnceLock<Edges>,
}

impl Slicer {
    pub(super) fn of(program: &Program) -> Self {
        let mut slicer = Self {
            units: Vec::new(),
            slot_unit: Vec::new(),
            by_name: HashMap::new(),
            kept_reads: BTreeSet::new(),
            retained: crate::redundant_sites::retained_headers(program),
            slot_ranges: HashMap::new(),
            next_slot: 0,
            edges: std::sync::OnceLock::new(),
        };
        slicer.visit(&program.statements, &mut Vec::new());
        slicer
    }

    fn visit(&mut self, statements: &[Stmt], path: &mut Vec<usize>) {
        for (index, statement) in statements.iter().enumerate() {
            path.push(index);
            match statement {
                Stmt::Namespace { body, .. } => self.visit(body, path),
                Stmt::Module {
                    signature: None,
                    body,
                    ..
                } => self.visit_module_items(body, path),
                _ => self.add(statement, path),
            }
            let _ = path.pop();
        }
    }

    fn visit_module_items(&mut self, items: &[osprey_ast::ModuleItem], path: &mut Vec<usize>) {
        for (index, item) in items.iter().enumerate() {
            path.push(index);
            match item.declaration.as_ref() {
                Stmt::Namespace { body, .. } => self.visit(body, path),
                Stmt::Module {
                    signature: None,
                    body,
                    ..
                } => self.visit_module_items(body, path),
                other => self.add(other, path),
            }
            let _ = path.pop();
        }
    }

    fn add(&mut self, statement: &Stmt, path: &[usize]) {
        let mut names = Names::default();
        osprey_ast::walk_statement(statement, &mut names);
        let mut reads = names.0;
        let slots = crate::redundant_sites::slot_count_with(statement, &self.retained);
        let start = self.next_slot;
        self.next_slot += slots;
        if slots > 0 {
            let _ = self
                .slot_ranges
                .insert(path.to_vec(), (start, self.next_slot));
        }
        let Some(name) = droppable(statement) else {
            self.kept_reads.extend(reads);
            self.slot_unit.extend(std::iter::repeat_n(None, slots));
            return;
        };
        let unit = self.units.len();
        for key in keys(name) {
            self.by_name.entry(key.to_owned()).or_default().push(unit);
        }
        if !name.is_empty() {
            let _ = reads.insert(name.to_owned());
        }
        self.units.push(Unit {
            path: path.to_vec(),
            reads,
        });
        self.slot_unit
            .extend(std::iter::repeat_n(Some(unit), slots));
    }

    /// The paths a proof erasing `members` keeps, or `None` when it keeps
    /// every declaration and the cut would save nothing. It keeps the
    /// declarations holding the erased annotations, everything that reads
    /// them (callers pin and default their types), and everything those read.
    pub(super) fn keeps(&self, members: &[usize]) -> Option<HashSet<Vec<usize>>> {
        let (deps, readers) = self.edges.get_or_init(|| self.link());
        let mut seeds = Vec::new();
        for member in members {
            seeds.extend(*self.slot_unit.get(*member)?);
        }
        let affected = reach(seeds, readers, self.units.len());
        let starts = (0..self.units.len()).filter(|unit| affected.get(*unit) == Some(&true));
        let roots: Vec<usize> = starts.chain(self.resolve(&self.kept_reads)).collect();
        let kept = reach(roots, deps, self.units.len());
        (!kept.iter().all(|kept| *kept)).then(|| {
            self.units
                .iter()
                .zip(kept)
                .filter(|(_, kept)| *kept)
                .map(|(unit, _)| unit.path.clone())
                .collect()
        })
    }

    /// Cut `program` to only the declarations needed for `members` and erase
    /// `erasing` on those kept declarations alone, avoiding cloning or walking
    /// dropped declarations ([ANALYZER-PERF-SCC]).
    pub(super) fn cut_and_erase(
        &self,
        program: &Program,
        members: &[usize],
        erasing: &BTreeSet<usize>,
    ) -> Option<Program> {
        let kept = self.keeps(members)?;
        let erase = ErasePlan {
            erasing,
            retained: &self.retained,
            slot_ranges: &self.slot_ranges,
        };
        let ctx = CutSpec {
            kept: &kept,
            erase: Some(&erase),
        };
        Some(Program {
            statements: cut_statements(&program.statements, &ctx, &mut Vec::new()),
            doc: program.doc.clone(),
        })
    }

    /// What every declaration reads, and what reads it, by unit.
    fn link(&self) -> Edges {
        let mut deps = vec![Vec::new(); self.units.len()];
        let mut readers = vec![Vec::new(); self.units.len()];
        for (unit, read) in self.units.iter().enumerate() {
            for target in self.resolve(&read.reads) {
                if let Some(list) = deps.get_mut(unit) {
                    list.push(target);
                }
                if let Some(list) = readers.get_mut(target) {
                    list.push(unit);
                }
            }
        }
        (deps, readers)
    }

    /// The units the names in `reads` can refer to.
    fn resolve(&self, reads: &BTreeSet<String>) -> Vec<usize> {
        reads
            .iter()
            .flat_map(|read| keys(read).filter_map(|key| self.by_name.get(key)).flatten())
            .copied()
            .collect()
    }
}

type Edges = (Vec<Vec<usize>>, Vec<Vec<usize>>);

/// Every name a statement mentions that can resolve to a declaration:
/// identifiers, paths, methods and operators, ignoring shadowing, so a cut
/// never misses a declaration the proof reads.
#[derive(Default)]
struct Names(BTreeSet<String>);

impl osprey_ast::AstVisitor for Names {
    fn expression(&mut self, expression: &osprey_ast::Expr) {
        use osprey_ast::Expr;
        let name = match expression {
            Expr::Identifier(name)
            | Expr::MethodCall { method: name, .. }
            | Expr::Binary { op: name, .. }
            | Expr::Unary { op: name, .. } => name.clone(),
            Expr::Path(path) => path.to_string(),
            _ => return,
        };
        let _ = self.0.insert(name);
    }
}

/// Every unit reachable from `roots` along `edges`, as a membership table.
fn reach(roots: Vec<usize>, edges: &[Vec<usize>], count: usize) -> Vec<bool> {
    let mut seen = vec![false; count];
    let mut pending = roots;
    while let Some(unit) = pending.pop() {
        if let Some(slot) = seen.get_mut(unit)
            && !std::mem::replace(slot, true)
        {
            pending.extend(edges.get(unit).into_iter().flatten().copied());
        }
    }
    seen
}

struct ErasePlan<'a> {
    erasing: &'a BTreeSet<usize>,
    retained: &'a HashSet<(u32, u32)>,
    slot_ranges: &'a HashMap<Vec<usize>, (usize, usize)>,
}

struct CutSpec<'a> {
    kept: &'a HashSet<Vec<usize>>,
    erase: Option<&'a ErasePlan<'a>>,
}

/// `program` with only the droppable declarations at `kept` paths.
pub(super) fn cut(program: &Program, kept: &HashSet<Vec<usize>>) -> Program {
    let ctx = CutSpec { kept, erase: None };
    Program {
        statements: cut_statements(&program.statements, &ctx, &mut Vec::new()),
        doc: program.doc.clone(),
    }
}

fn cut_statements(statements: &[Stmt], ctx: &CutSpec<'_>, path: &mut Vec<usize>) -> Vec<Stmt> {
    let mut out = Vec::new();
    for (index, statement) in statements.iter().enumerate() {
        path.push(index);
        if let Some(kept_stmt) = cut_statement(statement, ctx, path) {
            out.push(kept_stmt);
        }
        let _ = path.pop();
    }
    out
}

fn cut_module_items(
    items: &[osprey_ast::ModuleItem],
    ctx: &CutSpec<'_>,
    path: &mut Vec<usize>,
) -> Vec<osprey_ast::ModuleItem> {
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        path.push(index);
        if let Some(declaration) = cut_statement(item.declaration.as_ref(), ctx, path) {
            out.push(osprey_ast::ModuleItem {
                declaration: Box::new(declaration),
                ..item.clone()
            });
        }
        let _ = path.pop();
    }
    out
}

fn cut_statement(statement: &Stmt, ctx: &CutSpec<'_>, path: &mut Vec<usize>) -> Option<Stmt> {
    match statement {
        Stmt::Namespace {
            name,
            body,
            file_scoped,
            doc,
            inner_doc,
            position,
        } => Some(Stmt::Namespace {
            name: name.clone(),
            body: cut_statements(body, ctx, path),
            file_scoped: *file_scoped,
            doc: doc.clone(),
            inner_doc: inner_doc.clone(),
            position: *position,
        }),
        Stmt::Module {
            path: mod_path,
            kind,
            signature: None,
            body,
            doc,
            inner_doc,
            position,
        } => Some(Stmt::Module {
            path: mod_path.clone(),
            kind: *kind,
            signature: None,
            body: cut_module_items(body, ctx, path),
            doc: doc.clone(),
            inner_doc: inner_doc.clone(),
            position: *position,
        }),
        other if droppable(other).is_none() || ctx.kept.contains(path.as_slice()) => {
            let mut cloned = other.clone();
            if let Some(plan) = ctx.erase
                && let Some(&(start, end)) = plan.slot_ranges.get(path.as_slice())
                && plan.erasing.range(start..end).next().is_some()
            {
                crate::redundant_sites::erase_statement(
                    &mut cloned,
                    plan.retained,
                    start,
                    &mut |slot| !plan.erasing.contains(&slot),
                );
            }
            Some(cloned)
        }
        _ => None,
    }
}

/// The name a droppable declaration binds; `None` for one every cut keeps
/// (types, effects, imports, externs, modules) because the checker reads it
/// through more than value names. Top-level expressions and assignments bind
/// nothing and nothing reads them, so a cut keeps one only when a proof
/// erases an annotation inside it.
fn droppable(statement: &Stmt) -> Option<&str> {
    match statement {
        Stmt::Function { name, .. } | Stmt::Let { name, .. } | Stmt::Signature { name, .. } => {
            Some(name)
        }
        Stmt::Expr { .. } | Stmt::Assignment { .. } => Some(""),
        _ => None,
    }
}

/// A name and its last segment, so a qualified read finds the declaration.
fn keys(name: &str) -> impl Iterator<Item = &str> {
    let last = name.rsplit(['.', ':']).next().unwrap_or(name);
    [name, last].into_iter().filter(|key| !key.is_empty())
}
