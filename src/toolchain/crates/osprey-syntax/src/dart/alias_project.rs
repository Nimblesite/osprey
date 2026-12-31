//! The functions of a Dart project, by the names a call has for them
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_lazy::Lazy;
use super::ast::{DartClass, DartCtor, DartDecl, DartFile, DartFn, DartParam, DartType, DartVar};
use super::constants::Constants;
use super::hierarchy::ProjectIndex;
use super::implied_calls::dart_name;
use osprey_ast::fast_hash::FastMap;
use std::collections::{BTreeMap, BTreeSet};

pub(super) enum Code<'p> {
    Function(&'p DartFn),
    Constructor(&'p DartClass, &'p DartCtor),
    /// The constructor of a class that declares none.
    Implicit(&'p DartClass),
    /// What a file's top-level variables start as.
    TopLevel(&'p DartFile),
}

/// Code with a name, which runs with parameters of its own.
pub(super) struct Function<'p> {
    /// The file that declares it, by its place in the project.
    pub(super) file: usize,
    /// The class or enum it is a member of, or an empty name.
    pub(super) owner: &'p str,
    pub(super) class: Option<&'p DartClass>,
    /// How a message names it.
    pub(super) name: String,
    pub(super) params: &'p [DartParam],
    pub(super) code: Code<'p>,
}

pub(super) struct Project<'p> {
    pub(super) index: &'p ProjectIndex,
    pub(super) functions: Vec<Function<'p>>,
    top_level: BTreeMap<String, Vec<usize>>,
    /// Methods, getters and, as `set_name`, setters.
    members: BTreeMap<String, Vec<usize>>,
    /// Constructors as `Box.` and `Box.of`.
    constructors: BTreeMap<String, Vec<usize>>,
    /// The top-level variables.
    variables: BTreeSet<&'p str>,
    /// The outer variables that hold a collection no program may change.
    pub(super) constants: Constants,
    /// What its lazy code reads.
    pub(super) lazy: Lazy,
    /// Precomputed class ancestry (`class` + supertypes), nearest first (#973).
    kins: FastMap<String, Vec<String>>,
}

impl<'p> Project<'p> {
    pub(super) fn of(files: &[&'p DartFile], index: &'p ProjectIndex) -> Self {
        let mut project = Self::without_lazy(files, index);
        project.lazy = Lazy::of(files, &project.functions, index);
        project
    }

    /// The project before anything is known of its lazy code.
    pub(super) fn without_lazy(files: &[&'p DartFile], index: &'p ProjectIndex) -> Self {
        let mut project = Self {
            index,
            functions: Vec::new(),
            top_level: BTreeMap::new(),
            members: BTreeMap::new(),
            constructors: BTreeMap::new(),
            variables: BTreeSet::new(),
            constants: Constants::of(files),
            lazy: Lazy::default(),
            kins: build_kins(index),
        };
        for (at, file) in files.iter().enumerate() {
            project.add_file(at, file);
        }
        project
    }

    fn add_file(&mut self, at: usize, file: &'p DartFile) {
        for decl in &file.decls {
            match decl {
                DartDecl::Class(class) => self.add_class(at, class),
                DartDecl::Enum { name, methods, .. } => {
                    for method in methods {
                        self.add_member(at, name, None, method);
                    }
                }
                DartDecl::Function(function) => self.add_top_level(at, function),
                _ => {}
            }
        }
        self.variables.extend(names_of_variables(file));
        let _id = self.add(at, ("", None), "", &[], Code::TopLevel(file));
    }

    fn add_top_level(&mut self, at: usize, function: &'p DartFn) {
        let code = Code::Function(function);
        let id = self.add(at, ("", None), &function.name, &function.params, code);
        let named = self.top_level.entry(function.name.clone());
        named.or_default().push(id);
    }

    fn add(
        &mut self,
        file: usize,
        (owner, class): (&'p str, Option<&'p DartClass>),
        name: &str,
        params: &'p [DartParam],
        code: Code<'p>,
    ) -> usize {
        self.functions.push(Function {
            file,
            owner,
            class,
            name: name.to_owned(),
            params,
            code,
        });
        self.functions.len().saturating_sub(1)
    }

    fn add_class(&mut self, file: usize, class: &'p DartClass) {
        for method in &class.methods {
            self.add_member(file, &class.name, Some(class), method);
        }
        let owner = (class.name.as_str(), Some(class));
        if class.constructors.is_empty() {
            let id = self.add(file, owner, &class.name, &[], Code::Implicit(class));
            let known = self.constructors.entry(format!("{}.", class.name));
            known.or_default().push(id);
        }
        for ctor in &class.constructors {
            let key = format!("{}.{}", class.name, ctor.named.as_deref().unwrap_or(""));
            let name = key.strip_suffix('.').unwrap_or(&key).to_owned();
            let id = self.add(
                file,
                owner,
                &name,
                &ctor.params,
                Code::Constructor(class, ctor),
            );
            self.constructors.entry(key).or_default().push(id);
        }
    }

    fn add_member(
        &mut self,
        file: usize,
        owner: &'p str,
        class: Option<&'p DartClass>,
        method: &'p DartFn,
    ) {
        let name = dart_name(&method.name);
        let id = self.add(
            file,
            (owner, class),
            name,
            &method.params,
            Code::Function(method),
        );
        self.members.entry(name.to_owned()).or_default().push(id);
    }

    pub(super) fn top_level(&self, name: &str) -> &[usize] {
        self.top_level.get(name).map_or(&[], Vec::as_slice)
    }

    pub(super) fn constructors(&self, class: &str, name: Option<&str>) -> &[usize] {
        let key = format!("{class}.{}", name.unwrap_or(""));
        self.constructors.get(&key).map_or(&[], Vec::as_slice)
    }

    /// What `x.name` may run: for an `x` of the class `owner`, the member it
    /// has and those that override it; else each member of that name.
    pub(super) fn members(&self, owner: Option<&str>, name: &str) -> Vec<usize> {
        let all = self.members.get(name).map_or(&[][..], Vec::as_slice);
        let Some(class) = owner else {
            let extended = self.extension_members(name);
            return all.iter().copied().chain(extended).collect();
        };
        let inherited = self.find_inherited(class, all);
        let overriding = all.iter().copied().filter(|id| {
            self.functions
                .get(*id)
                .is_some_and(|f| f.owner != class && self.has_kin(f.owner, class))
        });
        let found: Vec<_> = inherited.into_iter().chain(overriding).collect();
        if found.is_empty() {
            self.extension_members(name)
        } else {
            found
        }
    }

    fn find_inherited(&self, class: &str, all: &[usize]) -> Option<usize> {
        let of = |id: &usize| self.functions.get(*id).map(|f| f.owner);
        match self.kins.get(class) {
            Some(kin) => kin
                .iter()
                .find_map(|above| all.iter().copied().find(|id| of(id) == Some(above))),
            None => all.iter().copied().find(|id| of(id) == Some(class)),
        }
    }

    fn has_kin(&self, owner: &str, ancestor: &str) -> bool {
        self.kins
            .get(owner)
            .is_some_and(|kin| kin.iter().any(|above| above == ancestor))
    }

    pub(super) fn extension_members(&self, name: &str) -> Vec<usize> {
        let extensions = self.index.extensions.iter();
        let named = extensions.filter(|extension| extension.member == name);
        named
            .flat_map(|extension| self.top_level(&extension.function))
            .copied()
            .collect()
    }

    /// `class` and every class it extends, mixes in or implements, the nearest
    /// first.
    pub(super) fn kin(&self, class: &str) -> Vec<String> {
        self.kins
            .get(class)
            .cloned()
            .unwrap_or_else(|| vec![class.to_owned()])
    }

    /// Whether a file declares the top-level variable `name`.
    pub(super) fn has_variable(&self, name: &str) -> bool {
        self.variables.contains(name)
    }
}

fn build_kins(index: &ProjectIndex) -> FastMap<String, Vec<String>> {
    index
        .classes
        .keys()
        .map(|class| (class.clone(), compute_kin(index, class)))
        .collect()
}

fn compute_kin(index: &ProjectIndex, class: &str) -> Vec<String> {
    let mut found = vec![class.to_owned()];
    let mut next = 0;
    while let Some(name) = found.get(next).cloned() {
        next = next.saturating_add(1);
        if let Some((_, cls)) = index.classes.get(&name) {
            push_supertypes(cls, &mut found);
        }
    }
    found
}

fn push_supertypes(class: &DartClass, found: &mut Vec<String>) {
    let above = class
        .superclass
        .iter()
        .chain(&class.mixins)
        .chain(&class.interfaces)
        .chain(&class.constraints);
    for ty in above {
        if let DartType::Named { name, .. } = ty
            && !found.contains(name)
        {
            found.push(name.clone());
        }
    }
}

pub(super) fn top_level_variables(file: &DartFile) -> impl Iterator<Item = &DartVar> {
    file.decls.iter().filter_map(|decl| match decl {
        DartDecl::Var(var) => Some(var),
        _ => None,
    })
}

fn names_of_variables(file: &DartFile) -> impl Iterator<Item = &str> {
    top_level_variables(file).map(|var| var.name.as_str())
}
