//! How a statement reads the names it mentions [GC-ARC-PERCEUS]: the most
//! times any one path reads each, and whether a read may not run. A binding
//! may give its value away only where no path reads it twice
//! ([`super::moves`]).
use crate::tco::accumulator::{inserts, keeps_builtins, reads_list, rebinds};
use osprey_ast::{Expr, InterpolatedPart, Stmt};
use std::collections::{BTreeMap, BTreeSet};

/// Operators that always evaluate both operands, each once.
const STRICT: [&str; 11] = ["+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">="];
/// "More than once": every larger count means the same.
const MANY: u8 = 2;

/// The reads one expression makes.
#[derive(Default)]
pub(super) struct Reads<'a> {
    cg: Option<&'a super::Codegen>,
    /// The most reads of each name along any one path, capped at [`MANY`].
    most: BTreeMap<String, u8>,
    /// Names with a read that runs on only some paths.
    sometimes: BTreeSet<String>,
    /// Whether what is being visited runs on only some paths.
    branching: bool,
    /// Names read whole: by name, not only through a field of theirs.
    whole: BTreeSet<String>,
    /// The field paths read out of each name on every path, with how often.
    parts: BTreeMap<String, BTreeMap<String, u8>>,
    /// Lists whose next version is being made, while the element is computed.
    /// The insert takes the list only after that, so a builtin reading it there
    /// is not a second read: `listAppend(xs, length(xs))` may move `xs`.
    growing: Vec<String>,
    /// Bases of the updates being visited [MEM-REUSE-RECORD]: the new field
    /// values are lowered before the update takes its base.
    updating: Vec<String>,
    /// Whether what is being visited is a `match` subject whose arms bind
    /// nothing: its value is used up before any arm runs [MEM-REUSE-WHEN].
    early: bool,
    /// Whether the list builtins' names still mean the builtins.
    builtins: bool,
}

/// The binding a chain of field reads starts at, and the path it follows:
/// `("a", "b.c")` for `a.b.c`.
fn field_path(e: &Expr) -> Option<(&str, String)> {
    let Expr::FieldAccess { target, field } = e else {
        return None;
    };
    match target.as_ref() {
        Expr::Identifier(root) => Some((root, field.clone())),
        inner => field_path(inner).map(|(root, path)| (root, format!("{path}.{field}"))),
    }
}

/// Whether each path is read once and none runs through another: every read
/// then names a field slot no other read names.
fn apart(paths: &BTreeMap<String, u8>) -> bool {
    let within = |outer: &String, inner: &String| inner.starts_with(&format!("{outer}."));
    paths.values().all(|reads| *reads == 1)
        && !paths.keys().any(|p| paths.keys().any(|q| within(p, q)))
}

/// Whether no arm binds a name: nothing of the subject outlives the choice.
fn binds_nothing(arms: &[osprey_ast::MatchArm]) -> bool {
    let binds = |arm: &osprey_ast::MatchArm| osprey_ast::freevars::pattern_bindings(&arm.pattern);
    arms.iter().all(|arm| binds(arm).is_empty())
}

/// The expression an interpolated part embeds, if it embeds one.
fn embedded(part: &InterpolatedPart) -> Option<&Expr> {
    match part {
        InterpolatedPart::Expr(e) => Some(e),
        InterpolatedPart::Text(_) => None,
    }
}

impl<'ctx> Reads<'ctx> {
    /// The reads of `value`; `builtins` says the list builtins are not redefined.
    pub(super) fn of(value: &Expr, cg: Option<&'ctx super::Codegen>) -> Self {
        let builtins = cg.is_none_or(crate::tco::accumulator::builtins_stand);
        let mut reads = Reads {
            cg,
            builtins,
            ..Reads::default()
        };
        reads.visit(value);
        reads
    }

    /// Names read, with whether some path reads them more than once.
    pub(super) fn counted(&self) -> impl Iterator<Item = (&String, bool)> {
        self.most.iter().map(|(name, most)| (name, *most >= MANY))
    }

    /// Whether a read of `name` runs on only some paths.
    pub(super) fn sometimes(&self, name: &str) -> bool {
        self.sometimes.contains(name)
    }

    /// Whether some path reads `name` more than once, other than through
    /// fields that are each read once.
    pub(super) fn shares(&self, name: &str) -> bool {
        self.most.get(name).is_some_and(|most| *most >= MANY)
            && !self.split().any(|split| split == name)
    }

    /// Names read only through fields, each field once and none inside
    /// another: a binding of these can give up every field it is read for
    /// [MEM-OWNERSHIP-STATIC-PATHS].
    pub(super) fn split(&self) -> impl Iterator<Item = &String> {
        let parts = self.parts.iter();
        parts
            .filter(|(name, paths)| !self.whole.contains(*name) && apart(paths))
            .map(|(name, _)| name)
    }

    /// Whether a field read out of `root` here is over before anything takes
    /// `root`: in a new field value of an update of `root`, or in a `match`
    /// subject with nothing having read `root` whole before it.
    fn ends_first(&self, root: &str) -> bool {
        self.updating.iter().any(|base| base == root) || (self.early && !self.whole.contains(root))
    }

    /// `name` is read `count` more times on the path being visited.
    pub(super) fn add(&mut self, name: &str, count: u8) {
        self.count(name, count);
        let _ = self.whole.insert(name.to_owned());
    }

    fn count(&mut self, name: &str, count: u8) {
        let most = self.most.entry(name.to_owned()).or_default();
        *most = most.saturating_add(count).min(MANY);
        if self.branching {
            let _ = self.sometimes.insert(name.to_owned());
        }
    }

    /// `name` is read once more, through the field path `path` only.
    fn add_part(&mut self, name: &str, path: String) {
        self.count(name, 1);
        let reads = self.parts.entry(name.to_owned()).or_default();
        let reads = reads.entry(path).or_default();
        *reads = reads.saturating_add(1).min(MANY);
    }

    /// Every name `e` mentions is read `count` times: once each for what a
    /// closure captures, [`MANY`] for a form that may repeat or defer.
    fn mention(&mut self, e: &Expr, count: u8) {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(e, &mut free);
        for name in &free {
            self.add(name, count);
        }
    }

    fn visit(&mut self, e: &Expr) {
        match e {
            Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => {}
            Expr::Identifier(name) => self.add(name, 1),
            // A closure cell is built once and takes each capture once.
            Expr::Lambda { .. } => self.mention(e, 1),
            Expr::List(items, _) => self.visit_all(items),
            Expr::InterpolatedStr(parts) => self.visit_all(parts.iter().filter_map(embedded)),
            Expr::FieldAccess { target, .. } => match field_path(e) {
                // Read before the update takes its base: no second read.
                Some((root, _)) if self.ends_first(root) => {}
                Some((root, path)) => self.add_part(root, path),
                None => self.visit(target),
            },
            Expr::Unary { operand, .. } => self.visit(operand),
            Expr::TypeConstructor { name, fields, .. } => {
                self.add(name, MANY);
                self.visit_all(fields.iter().map(|field| &field.value));
            }
            // An updated copy reads its base once, then each new field.
            Expr::Update { record, fields } => {
                let reuses = self.cg.is_some_and(super::reuses);
                self.updating.extend(reuses.then(|| record.clone()));
                self.visit_all(fields.iter().map(|field| &field.value));
                self.updating
                    .truncate(self.updating.len() - usize::from(reuses));
                self.add(record, 1);
            }
            _ => self.visit_control(e),
        }
    }

    /// Calls, and the forms that choose between paths.
    fn visit_control(&mut self, e: &Expr) {
        match e {
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => {
                self.visit(function);
                self.arguments(function, arguments);
                self.visit_all(named_arguments.iter().map(|argument| &argument.value));
            }
            Expr::Binary {
                op, left, right, ..
            } => self.binary(op, left, right),
            Expr::Match { value, arms } => {
                let outer = self.early;
                self.early = self.cg.is_some_and(super::reuses) && binds_nothing(arms);
                self.before_insert(value, arms.iter().map(|arm| &arm.body));
                self.early = outer;
                let builtins = self.builtins;
                self.branches(
                    arms.iter()
                        .map(|arm| (builtins && keeps_builtins(arm), &arm.body)),
                );
            }
            Expr::Block {
                statements, value, ..
            } => self.block(statements, value.as_deref()),
            _ => self.mention(e, MANY),
        }
    }

    /// A call's positional arguments, in the order they run.
    fn arguments(&mut self, function: &Expr, arguments: &[Expr]) {
        let builtin = match crate::expr::unapplied(function) {
            Expr::Identifier(name) if self.builtins => name.as_str(),
            _ => "",
        };
        match arguments {
            [source @ Expr::Identifier(list), element] if inserts(builtin) => {
                self.add(list, 1);
                // An owned insert has already proved that every intermediate read
                // ends before the move. Keep all other argument reads.
                let prior = self.most.get(list).copied().filter(|_| {
                    self.cg.is_some_and(|cg| {
                        cg.tail
                            .owned_inserts
                            .contains_key(&crate::tco::accumulator::site(source))
                    })
                });
                self.growing.push(list.clone());
                self.visit(element);
                drop(self.growing.pop());
                if let Some(count) = prior {
                    let _ = self.most.insert(list.clone(), count);
                }
            }
            [Expr::Identifier(list), rest @ ..]
                if reads_list(builtin) && self.growing.contains(list) =>
            {
                self.visit_all(rest);
            }
            _ => {
                let callee = self
                    .cg
                    .and_then(|cg| match crate::expr::unapplied(function) {
                        Expr::Identifier(name) => Some((cg, name.as_str())),
                        _ => None,
                    });
                for (i, arg) in arguments.iter().enumerate() {
                    let borrowed = matches!(arg, Expr::Identifier(list)
                    if self.growing.contains(list)
                        && callee.is_some_and(|(cg, c)| {
                            crate::tco::accumulator::borrows_arg(cg, c, i)
                                && is_scalar_list(cg, list)
                        }));
                    if !borrowed {
                        self.visit(arg);
                    }
                }
            }
        }
    }

    fn visit_all<'a>(&mut self, operands: impl IntoIterator<Item = &'a Expr>) {
        for operand in operands {
            self.visit(operand);
        }
    }

    /// A strict operator runs both operands; any other may skip its right one.
    fn binary(&mut self, op: &str, left: &Expr, right: &Expr) {
        self.visit(left);
        if STRICT.contains(&op) {
            self.visit(right);
        } else {
            self.branches([(self.builtins, right)]);
        }
    }

    /// Exactly one of `bodies` runs, or none: a path reads each name as often
    /// as the body that reads it most. Each body comes with whether the list
    /// builtins keep their meaning in it.
    fn branches<'a>(&mut self, bodies: impl IntoIterator<Item = (bool, &'a Expr)>) {
        let mut joined: BTreeMap<String, u8> = BTreeMap::new();
        for (builtins, body) in bodies {
            let mut reads = Reads {
                cg: self.cg,
                growing: self.growing.clone(),
                updating: self.updating.clone(),
                whole: self.whole.clone(),
                builtins,
                ..Reads::default()
            };
            reads.visit(body);
            for (name, most) in reads.most {
                let widest = joined.entry(name).or_default();
                *widest = (*widest).max(most);
            }
        }
        let outer = std::mem::replace(&mut self.branching, true);
        for (name, most) in joined {
            self.add(&name, most);
        }
        self.branching = outer;
    }

    /// A block runs its statements in order, then its tail.
    fn block(&mut self, statements: &[Stmt], tail: Option<&Expr>) {
        let outer = self.builtins;
        for statement in statements {
            match statement {
                Stmt::Let { value, .. } if statements.len() == 1 => {
                    self.before_insert(value, tail.into_iter());
                }
                Stmt::Let { value, .. } | Stmt::Expr { value, .. } => self.visit(value),
                other => self.mention_statement(other),
            }
            self.builtins &= !rebinds(statement);
        }
        self.visit_all(tail);
        self.builtins = outer;
    }

    /// Any other statement may read what it mentions any number of times.
    fn mention_statement(&mut self, statement: &Stmt) {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents_of_stmts(
            std::slice::from_ref(statement),
            None,
            &mut free,
        );
        for name in &free {
            self.add(name, MANY);
        }
    }
}

/// A scalar read finishes before the next version consumes the list (#517, #619).
/// Keep counting borrowed payloads and any use after the insert.
impl Reads<'_> {
    fn before_insert<'a>(&mut self, value: &Expr, next: impl Iterator<Item = &'a Expr>) {
        let tails: Vec<&Expr> = next.collect();
        let lists = self
            .cg
            .filter(|_| self.builtins)
            .map_or_else(Vec::new, |cg| scalar_before_lists(cg, value, &tails));
        let mark = self.growing.len();
        self.growing.extend(lists);
        self.visit(value);
        self.growing.truncate(mark);
    }
}

fn scalar_before_lists(cg: &super::Codegen, value: &Expr, tails: &[&Expr]) -> Vec<String> {
    if cg.ownership.on {
        return Vec::new();
    }
    let mut candidates = BTreeSet::new();
    let mut blocked = BTreeSet::new();
    collect_before_reads(cg, value, &mut candidates, &mut blocked);
    candidates
        .into_iter()
        .filter(|list| !blocked.contains(list) && tails.iter().any(|tail| extends(cg, tail, list)))
        .collect()
}

fn is_scalar_list(cg: &super::Codegen, list: &str) -> bool {
    cg.lookup(list)
        .and_then(|val| crate::collections::tagged_elem(&val))
        .is_some_and(|tag| !crate::llty::elem_of_spelling(&tag).0.is_managed_ptr())
}

fn collect_before_reads(
    cg: &super::Codegen,
    expr: &Expr,
    candidates: &mut BTreeSet<String>,
    blocked: &mut BTreeSet<String>,
) {
    match expr {
        Expr::Lambda { .. } | Expr::Spawn { .. } | Expr::Handler { .. } | Expr::Select { .. } => {
            return;
        }
        Expr::Block { statements, .. } if statements.iter().any(rebinds) => return,
        Expr::Match { arms, .. } if !arms.iter().all(keeps_builtins) => return,
        Expr::Call {
            arguments,
            named_arguments,
            ..
        } => {
            if let [Expr::Identifier(list), ..] = arguments.as_slice() {
                match crate::expr::callee_name(expr) {
                    Some("length" | "listLength" | "isEmpty") => {
                        let _ = candidates.insert(list.clone());
                    }
                    Some("listGet") if is_scalar_list(cg, list) => {
                        let _ = candidates.insert(list.clone());
                    }
                    Some("listGet") => {
                        let _ = blocked.insert(list.clone());
                    }
                    _ => {}
                }
            }
            if named_arguments.is_empty()
                && let Some(callee) = crate::expr::callee_name(expr)
            {
                for (i, arg) in arguments.iter().enumerate() {
                    if let Expr::Identifier(list) = arg
                        && crate::tco::accumulator::borrows_arg(cg, callee, i)
                        && is_scalar_list(cg, list)
                    {
                        let _ = candidates.insert(list.clone());
                    }
                }
            }
        }
        _ => {}
    }
    osprey_ast::AstNode::Expression(expr).for_each_child(|child| {
        if let osprey_ast::AstNode::Expression(inner) = child {
            collect_before_reads(cg, inner, candidates, blocked);
        }
    });
}

fn extends(cg: &super::Codegen, tail: &Expr, list: &str) -> bool {
    match crate::tco::unwrap_block(tail) {
        call @ Expr::Call {
            arguments,
            named_arguments,
            ..
        } => {
            let callee = crate::expr::callee_name(call);
            arguments.iter().enumerate().any(|(idx, arg)| match arg {
                Expr::Identifier(name) if name == list => {
                    cg.tail
                        .owned_inserts
                        .contains_key(&crate::tco::accumulator::site(arg))
                        || (named_arguments.is_empty()
                            && callee.is_some_and(|c| super::params::owns(cg, c, idx)))
                }
                Expr::Call { .. } => extends(cg, arg, list),
                _ => false,
            })
        }
        Expr::Match { arms, .. } => arms.iter().any(|arm| extends(cg, &arm.body, list)),
        Expr::Block {
            statements, value, ..
        } => {
            value.as_deref().is_some_and(|v| extends(cg, v, list))
                || statements.iter().any(|stmt| {
                    matches!(stmt, Stmt::Let { value, .. } | Stmt::Expr { value, .. } if extends(cg, value, list))
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often `listAppend(xs, element)` counts a read of `xs`.
    fn reads_of_xs(element: &str) -> Option<u8> {
        let parsed = osprey_syntax::parse_program(&format!("listAppend(xs, {element})\n"));
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let [Stmt::Expr { value, .. }] = parsed.program.statements.as_slice() else {
            panic!("one expression: {:?}", parsed.program.statements);
        };
        Reads::of(value, None).most.get("xs").copied()
    }

    #[test]
    fn a_builtin_shadowed_where_it_is_called_counts_as_a_read() {
        for element in [
            "length(xs)",
            "{\n let size = 1\n length(xs)\n}",
            "{\n let first = length(xs)\n let length = first\n length\n}",
        ] {
            assert_eq!(reads_of_xs(element), Some(1), "{element}");
        }
        for element in [
            "{\n let length = keep\n length(xs)\n}",
            "{\n fn length(ys: List<int>) -> int = keep(ys)\n length(xs)\n}",
            "match keep { length => length(xs) }",
            "{\n let listGet = keep\n match 1 { _ => listGet(xs, 0) }\n}",
        ] {
            assert_eq!(reads_of_xs(element), Some(MANY), "{element}");
        }
    }
}
