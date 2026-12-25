//! [FLAVOR-DART-PRIVATE-NAMES] A name that starts with `_` belongs to its
//! library, so two libraries may each have a `_count`. A class that extends,
//! mixes in or implements one of another library gets that one's members, and
//! with them the names its code reads. Where both libraries declare a name, the
//! later one's is kept apart here, before the file is parsed for good.
use super::ast::{DartClass, DartDecl, DartFile, DartType};
use super::hierarchy::ProjectIndex;
use super::library::DartLibrary;
use super::library_parts::SyntaxFile;
use super::lower::Lowerer;
use super::token::{StrPart, Token, TokenKind};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What a private name of one library is called instead.
pub(super) type Renames = Rc<BTreeMap<String, String>>;

/// Between a private name and the library it is from: no Dart name has one.
const FROM: char = '.';

/// `name` as the program spells it.
pub(super) fn written(name: &str) -> &str {
    match name.split_once(FROM) {
        Some((start, _)) if start.starts_with('_') => start,
        _ => name,
    }
}

fn is_private(name: &str) -> bool {
    name.starts_with('_') && name.contains(|letter| letter != '_')
}

/// The private functions and variables of `file` outside a class.
fn top_level(file: &DartFile) -> BTreeSet<&str> {
    let names = file.decls.iter().filter_map(|decl| match decl {
        DartDecl::Function(function) => Some(function.name.as_str()),
        DartDecl::Var(var) => Some(var.name.as_str()),
        _ => None,
    });
    names.filter(|name| is_private(name)).collect()
}

/// The private functions, variables and members that `file` declares.
fn declared(file: &DartFile) -> BTreeSet<&str> {
    let mut names = top_level(file);
    for decl in &file.decls {
        if let DartDecl::Class(class) = decl {
            let fields = class.fields.iter().map(|field| field.name.as_str());
            let methods = class.methods.iter().map(|method| method.name.as_str());
            names.extend(fields.chain(methods).filter(|name| is_private(name)));
        }
    }
    names
}

/// Each class of the project with the file it is in.
type Classes = BTreeMap<String, (usize, DartClass)>;

fn classes(files: &[SyntaxFile]) -> Classes {
    let mut classes = Classes::new();
    for (at, file) in files.iter().enumerate() {
        for decl in file.iter().flat_map(|(file, _)| &file.decls) {
            if let DartDecl::Class(class) = decl {
                drop(classes.insert(class.name.clone(), (at, class.clone())));
            }
        }
    }
    classes
}

fn above(class: &DartClass) -> impl Iterator<Item = &str> {
    let types = class.superclass.iter().chain(&class.mixins);
    let types = types.chain(&class.constraints).chain(&class.interfaces);
    types.filter_map(|ty| match ty {
        DartType::Named { name, .. } => Some(name.as_str()),
        _ => None,
    })
}

/// The files that `class` and everything above it are in, each with the name
/// of one such class.
fn files_of<'c>(classes: &'c Classes, class: &'c DartClass) -> BTreeMap<usize, &'c str> {
    let mut seen = BTreeSet::new();
    let mut files = BTreeMap::new();
    let mut open = vec![class.name.as_str()];
    while let Some(name) = open.pop() {
        if let Some((at, class)) = classes.get(name)
            && seen.insert(name)
        {
            let _ = files.insert(*at, name);
            open.extend(above(class));
        }
    }
    files
}

/// What each file has to call its private names, for the files that share one
/// with an earlier file that a class of theirs is built on, or the reverse.
pub(super) fn kept_apart(
    files: &[SyntaxFile],
    libraries: &[Option<DartLibrary<'_>>],
) -> BTreeMap<usize, Renames> {
    let classes = classes(files);
    let mut names: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    let mut shared: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for (_, class) in classes.values() {
        let mut earlier: BTreeSet<&str> = BTreeSet::new();
        for at in files_of(&classes, class).into_keys() {
            let Some(Some((file, _))) = files.get(at) else {
                continue;
            };
            let own = names.entry(at).or_insert_with(|| declared(file));
            let again = own.intersection(&earlier).copied();
            shared.entry(at).or_default().extend(again);
            earlier.extend(own.iter());
        }
    }
    let renamed = shared.into_iter().filter(|(_, names)| !names.is_empty());
    let library = |at: usize| libraries.get(at).copied().flatten();
    let stem = |at| library(at).map_or_else(String::new, DartLibrary::stem);
    renamed
        .map(|(at, names)| {
            let own = |name: &str| (name.to_owned(), format!("{name}{FROM}{}{at}", stem(at)));
            (at, Rc::new(names.into_iter().map(own).collect()))
        })
        .collect()
}

/// The module that each private function or variable is in, for the files with
/// a class that one of another file is built on. One that two files declare has
/// none.
pub(super) type LentNames = BTreeMap<String, Option<(String, String)>>;

impl ProjectIndex {
    /// What a class of `files` may need of another file: the members it takes
    /// over read the private names of their own.
    pub(super) fn lent_names(&self, files: &[&DartFile]) -> LentNames {
        let mut lending = BTreeMap::new();
        for (own, class) in self.classes.values() {
            let mut related = files_of(&self.classes, class);
            let _ = related.remove(own);
            lending.append(&mut related);
        }
        let mut lent = LentNames::new();
        for (at, class) in lending {
            let home = self.class_modules.get(class);
            for name in files.get(at).into_iter().flat_map(|file| top_level(file)) {
                let first = !lent.contains_key(name);
                drop(lent.insert(name.to_owned(), home.filter(|_| first).cloned()));
            }
        }
        lent
    }
}

impl Lowerer<'_> {
    /// Imports `name`, a private one of another file, for the class being
    /// lowered when it is built on a class of that file.
    pub(super) fn borrow_private(&mut self, name: &str) {
        let (Some(index), Some(class)) = (self.project, self.class_scope) else {
            return;
        };
        let Some(Some(home)) = index.lent_names.get(name) else {
            return;
        };
        let modules = files_of(&index.classes, class).into_values();
        let mut modules = modules.filter_map(|class| index.class_modules.get(class));
        if modules.any(|module| module == home) {
            self.record_import(home, name);
        }
    }
}

/// `tokens` with the private names of their library as `renames` has them.
pub(super) fn rename(tokens: &mut [Token], renames: &Renames) {
    if renames.is_empty() {
        return;
    }
    let apart = |name: &mut String| {
        if let Some(other) = renames.get(name) {
            name.clone_from(other);
        }
    };
    for token in tokens {
        match &mut token.kind {
            TokenKind::Ident(name) => apart(name),
            TokenKind::Interpolated(parts) => {
                for part in parts {
                    if let StrPart::Ident(name) = part {
                        apart(name);
                    }
                }
            }
            _ => {}
        }
    }
}
