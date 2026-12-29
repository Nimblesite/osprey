//! Cross-file Dart class hierarchy, vtable, and Flutter widget subclass index
//! ([FLAVOR-DART-SUBCLASS]).
use super::ast::{DartClass, DartDecl, DartExpr, DartField, DartFile, DartFn, DartParam, DartType};
use super::barrels::Barrels;
use super::library::DartLibrary;
use super::lower::{param_is_nullable, pascal_case, superclass_name, CtorSig};
use super::token::Comment;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Project-wide constructor call metadata for a cross-file subclass whose
/// constructor lowers to `ClassName_new(...)`.
#[derive(Debug, Clone)]
pub(super) struct SubclassCtor {
    pub(super) fn_name: String,
    pub(super) param_order: Vec<String>,
    pub(super) positional: Vec<String>,
    pub(super) defaults: Vec<(String, DartExpr)>,
    pub(super) generic_vtable: bool,
}

/// Abstract/open base class lowered as a record-of-closures vtable.
#[derive(Debug, Clone)]
pub(super) struct VtableBase {
    pub(super) fields: Vec<DartField>,
    pub(super) methods: Vec<DartFn>,
    pub(super) nominal_runtime_type: bool,
    /// A concrete member declares type parameters, so its tag names the
    /// class without the arguments `runtimeType` must show.
    pub(super) generic_members: bool,
}

/// Signature metadata for a static method or named/factory constructor.
#[derive(Debug, Clone)]
pub(super) struct StaticCallSig {
    /// How many of `params` have no name to be given by.
    pub(super) positional: usize,
    pub(super) params: Vec<(String, Option<DartExpr>, Option<DartType>)>,
}

/// Shared project-wide class metadata collected across all `.dart` files.
#[derive(Debug, Default)]
pub(super) struct ProjectIndex {
    pub(super) classes: BTreeMap<String, (usize, DartClass)>,
    pub(super) ctors: BTreeMap<String, CtorSig>,
    pub(super) vtable_bases: BTreeMap<String, VtableBase>,
    pub(super) subclass_ctors: BTreeMap<String, SubclassCtor>,
    pub(super) receiver_witnesses: BTreeMap<String, Vec<(String, DartType)>>,
    pub(super) stateless_fields: Option<Vec<String>>,
    pub(super) nominal_members: RefCell<BTreeMap<String, Option<Vec<String>>>>,
    /// The type-argument tuples each family's generic methods are called at
    /// ([FLAVOR-DART-GENERIC-VTABLE-METHODS]).
    pub(super) generic_slots: RefCell<super::generic_methods::GenericSlots>,
    pub(super) cycles: BTreeSet<String>,
    pub(super) exports: Barrels,
    pub(super) library_packages: BTreeSet<String>,
    /// Same-file sealed subclass variants -> their non-static field names (for `final Container c = ...`).
    pub(super) sealed_variants: BTreeMap<String, Vec<String>>,
    /// Each direct subclass of a same-file `sealed` class, to that class
    /// ([FLAVOR-DART-SEALED]).
    pub(super) sealed_parents: BTreeMap<String, String>,
    /// Getter names declared across project classes (`target.foo` -> `target.foo()`).
    pub(super) getters: BTreeSet<String>,
    /// Those of any kind whose reading runs code ([FLAVOR-DART-IMPERATIVE]).
    pub(super) running_getters: BTreeSet<String>,
    /// What shows when it runs ([FLAVOR-DART-LAZY-CODE]).
    pub(super) shows: super::lazy_code::Shows,
    /// Top-level Dart getters and runtime-initialized top-level variables (`foo` -> `foo()`).
    pub(super) top_getters: BTreeSet<String>,
    /// Top-level Dart setter property names (`foo = v` -> `set_foo(v)`).
    pub(super) top_setters: BTreeSet<String>,
    /// Concrete classes backed by an algebraic-effect mutable store (`C_Store`).
    pub(super) mutable_classes: BTreeSet<String>,
    /// Mutated static fields `(Class, field)` backed by single-slot effects.
    pub(super) mutable_statics: BTreeSet<(String, String)>,
    /// Defining library namespace for each class (`Author` -> mangled `author.dart` namespace).
    pub(super) class_namespaces: BTreeMap<String, String>,
    /// Defining library namespace for each top-level variable.
    pub(super) top_var_namespaces: BTreeMap<String, String>,
    /// Defining `(namespace, module)` for each class (for cross-namespace vtable slots).
    pub(super) class_modules: BTreeMap<String, (String, String)>,
    /// Inferred/declared Dart types for top-level variables (`libraryInstance` -> `Library`).
    pub(super) top_var_types: BTreeMap<String, DartType>,
    /// Positional parameter Dart types for top-level functions (e.g. `expect`, `isNot`).
    pub(super) top_fn_params: BTreeMap<String, Vec<Option<DartType>>>,
    /// Declared return Dart types for top-level functions (e.g. `startsWith` -> `Matcher<String>`).
    pub(super) top_fn_returns: BTreeMap<String, DartType>,
    /// Signatures of the generic top-level functions.
    pub(super) generic_fns: BTreeMap<String, DartFn>,
    pub(super) enum_members: BTreeMap<String, BTreeSet<String>>,
    /// Instance methods and getters declared on each enum (`EnumName` -> member names).
    pub(super) enum_methods: BTreeMap<String, BTreeSet<String>>,
    /// Setter property names declared across project classes (`target.foo = v` -> `target.set_foo(v)`).
    pub(super) setters: BTreeSet<String>,
    /// Static/factory callable signatures (`Class_method` -> param names, defaults, types).
    pub(super) static_sigs: BTreeMap<String, StaticCallSig>,
    /// Class names two libraries each declare: `classes` holds only one of
    /// them, so neither is resolved through it.
    pub(super) shared_class_names: BTreeSet<String>,
    /// Each vtable subclass's own fields its methods assign, kept in a cell
    /// store ([FLAVOR-DART-CELLS]).
    pub(super) cells: BTreeMap<String, BTreeSet<String>>,
    /// Each vtable family's subclass-field slots, by root ([FLAVOR-DART-MEMBER-SLOTS]).
    pub(super) member_slots: BTreeMap<String, Vec<super::member_slots::MemberSlot>>,
    /// Every extension member in the project ([FLAVOR-DART-EXTENSIONS]).
    pub(super) extensions: Vec<super::extensions::ExtensionMember>,
    /// Plain record classes carrying a runtime type tag
    /// ([FLAVOR-DART-RUNTIME-TAG]).
    pub(super) runtime_tags: BTreeSet<String>,
    /// Each set of record field names to the record typedefs declaring
    /// exactly those fields ([FLAVOR-DART-RECORDS]).
    pub(super) record_typedefs: BTreeMap<BTreeSet<String>, Vec<String>>,
    /// Function/type aliases declared via `typedef Name<P> = Target;`.
    pub(super) typedefs: BTreeMap<String, (Vec<String>, DartType)>,
    /// Concrete classes whose unnamed constructor is a non-redirecting `factory`.
    pub(super) factory_ctors: BTreeSet<String>,
    /// What the project does that another name for a collection would miss
    /// ([FLAVOR-DART-COLLECTION-ALIASES]).
    pub(super) aliases: super::collection_aliases::Aliases,
    /// Private names that classes of other files need
    /// ([FLAVOR-DART-PRIVATE-NAMES]).
    pub(super) lent_names: super::private_names::LentNames,
}

impl ProjectIndex {
    /// Index all classes, constructors, inheritance chains, exports, and cycles across `files`.
    pub(super) fn build(
        files: &[(&DartFile, &[Comment])],
        libraries: &[Option<DartLibrary<'_>>],
    ) -> Self {
        let mut index = Self::default();
        index.library_packages.extend(
            libraries
                .iter()
                .flatten()
                .map(|library| library.package.to_owned()),
        );
        index.collect_classes(files);
        for (name, (file_idx, _)) in &index.classes {
            if let Some((_, comments)) = files.get(*file_idx)
                && let Some((ns, module)) = file_header_ns_mod(comments)
            {
                drop(index.class_modules.insert(name.clone(), (ns, module)));
            } else if let Some(Some(lib)) = libraries.get(*file_idx) {
                let ns = lib.namespace();
                drop(index.class_namespaces.insert(name.clone(), ns.clone()));
                drop(
                    index
                        .class_modules
                        .insert(name.clone(), (ns, "Library".to_owned())),
                );
            }
        }
        let all: Vec<_> = files.iter().map(|(file, _)| *file).collect();
        index.lent_names = index.lent_names(&all);
        index.shows = super::lazy_code::Shows::of(all.iter().copied());
        index.running_getters = super::running_getters::running(all.iter().copied());
        index.collect_enums(files, libraries);
        index.collect_top_getters(files, libraries);
        index.collect_exports(files, libraries);
        index.collect_getters_and_statics();
        index.collect_extensions(files);
        index.detect_cycles();
        index.detect_stateless_variant();
        index.collect_vtable_bases();
        index.collect_lone_abstract_bases();
        index.collect_sealed_variants(files);
        index.widen_vtable_bases();
        index.mutable_classes = super::mutable_store::collect_mutable_classes(
            files,
            &index.classes,
            &index.vtable_bases,
        );
        index.mutable_classes.extend(
            files
                .iter()
                .flat_map(|(file, _)| file.slots.values().cloned()),
        );
        index.mutable_statics = super::static_cells::collect_mutable_statics(
            files,
            &index.classes,
            &index.mutable_classes,
        );
        index.top_getters.extend(
            index
                .mutable_statics
                .iter()
                .filter(|(cls, _)| cls.is_empty())
                .map(|(_, name)| name.clone()),
        );
        index.cells = super::cells::collect_cells(&index);
        let stores = index
            .cells
            .keys()
            .map(|name| super::cells::cells_class_name(name));
        index.mutable_classes.extend(stores);
        index.mark_generic_members();
        index.collect_member_slots();
        index.collect_ctors();
        index.collect_receiver_witnesses();
        index.collect_runtime_tags(files);
        index.collect_record_typedefs(files);
        index
    }

    fn collect_record_typedefs(&mut self, files: &[(&DartFile, &[Comment])]) {
        for (file, _) in files {
            for decl in &file.decls {
                if let DartDecl::Typedef {
                    name,
                    type_params,
                    record: Some(fields),
                    ..
                } = decl
                    && type_params.is_empty()
                {
                    let names = fields.iter().map(|(field, _)| field.clone()).collect();
                    self.record_typedefs
                        .entry(names)
                        .or_default()
                        .push(name.clone());
                }
            }
        }
    }

    fn collect_classes(&mut self, files: &[(&DartFile, &[Comment])]) {
        for (file_idx, (file, _)) in files.iter().enumerate() {
            for decl in &file.decls {
                if let DartDecl::Class(class) = decl {
                    let previous = self
                        .classes
                        .insert(class.name.clone(), (file_idx, class.clone()));
                    if previous.is_some_and(|(earlier, _)| earlier != file_idx) {
                        let _ = self.shared_class_names.insert(class.name.clone());
                    }
                }
            }
        }
    }

    fn collect_top_getters(
        &mut self,
        files: &[(&DartFile, &[Comment])],
        libraries: &[Option<DartLibrary<'_>>],
    ) {
        for ((file, _), lib) in files.iter().zip(libraries) {
            for decl in &file.decls {
                match decl {
                    DartDecl::Function(func) => {
                        if !func.type_params.is_empty() {
                            let signature = DartFn {
                                body: None,
                                ..func.clone()
                            };
                            drop(self.generic_fns.insert(func.name.clone(), signature));
                        }
                        if func.is_getter {
                            let _ = self.top_getters.insert(func.name.clone());
                        } else {
                            if func.is_setter
                                && let Some(prop) = func.name.strip_prefix("set_")
                            {
                                let _ = self.top_setters.insert(prop.to_owned());
                            }
                            let params: Vec<Option<DartType>> = func
                                .params
                                .iter()
                                .filter(|p| !p.is_named)
                                .map(|p| p.ty.clone())
                                .collect();
                            drop(self.top_fn_params.insert(func.name.clone(), params));
                        }
                        if let Some(ret) = &func.return_type {
                            drop(self.top_fn_returns.insert(func.name.clone(), ret.clone()));
                            if func.is_getter {
                                drop(self.top_var_types.insert(func.name.clone(), ret.clone()));
                            }
                        }
                        if !func.is_getter && !func.params.is_empty() {
                            let _ = self
                                .static_sigs
                                .entry(func.name.clone())
                                .or_insert_with(|| params_to_static_sig(&func.params));
                        }
                    }
                    DartDecl::Var(var) => {
                        if !super::lower::is_const_top_var(var) {
                            let _ = self.top_getters.insert(var.name.clone());
                        }
                        if let Some(library) = lib {
                            drop(
                                self.top_var_namespaces
                                    .insert(var.name.clone(), library.namespace()),
                            );
                        }
                        if let Some(ty) = top_var_inferred_type(var) {
                            drop(self.top_var_types.insert(var.name.clone(), ty));
                        }
                    }
                    DartDecl::Class(class) => {
                        super::lower_forms::collect_class_static_getters(
                            class,
                            &mut self.top_getters,
                        );
                    }
                    DartDecl::Typedef {
                        name,
                        type_params,
                        target,
                        record: None,
                        ..
                    } => {
                        drop(
                            self.typedefs
                                .insert(name.clone(), (type_params.clone(), target.clone())),
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}

pub(super) fn top_var_inferred_type(var: &super::ast::DartVar) -> Option<DartType> {
    if let Some(ty) = &var.ty {
        return Some(ty.clone());
    }
    written_type(var.init.as_ref()?, var.pos)
}

/// The type a literal or constructor call plainly has, an untyped list
/// literal taking its first element's.
pub(super) fn written_type(mut expr: &DartExpr, at: osprey_ast::Position) -> Option<DartType> {
    while let DartExpr::Cascade { target, .. } = expr {
        expr = target;
    }
    let (name, args, pos) = match expr {
        DartExpr::Int(_) => ("int".to_owned(), Vec::new(), at),
        DartExpr::Float(_) => ("double".to_owned(), Vec::new(), at),
        DartExpr::Bool(_) => ("bool".to_owned(), Vec::new(), at),
        DartExpr::Str(_) | DartExpr::Interpolated(_) => ("String".to_owned(), Vec::new(), at),
        DartExpr::List(_, _, Some(ty))
        | DartExpr::Map(_, _, Some(ty))
        | DartExpr::MapElements(_, _, Some(ty)) => return Some(ty.clone()),
        DartExpr::List(items, at, None) => {
            let elem = written_type(items.first()?, at.pos)?;
            ("List".to_owned(), vec![elem], at.pos)
        }
        DartExpr::Map(..) | DartExpr::MapElements(..) => ("Map".to_owned(), Vec::new(), at),
        DartExpr::Call {
            callee,
            type_args,
            pos,
            ..
        } => match callee.as_ref() {
            DartExpr::Ident(n) if n.chars().next().is_some_and(char::is_uppercase) => {
                (n.clone(), type_args.clone(), *pos)
            }
            _ => return None,
        },
        _ => return None,
    };
    Some(DartType::Named { name, args, pos })
}

impl ProjectIndex {
    fn collect_enums(
        &mut self,
        files: &[(&DartFile, &[Comment])],
        libraries: &[Option<DartLibrary<'_>>],
    ) {
        for (file_idx, (file, comments)) in files.iter().enumerate() {
            for declaration in &file.decls {
                if let DartDecl::Enum {
                    name,
                    variants,
                    methods,
                    ..
                } = declaration
                {
                    if let Some((ns, module)) = file_header_ns_mod(comments) {
                        drop(self.class_modules.insert(name.clone(), (ns, module)));
                    } else if let Some(Some(lib)) = libraries.get(file_idx) {
                        drop(
                            self.class_modules
                                .insert(name.clone(), (lib.namespace(), "Library".to_owned())),
                        );
                    }
                    self.enum_members
                        .entry(name.clone())
                        .or_default()
                        .extend(variants.iter().cloned());
                    self.enum_methods.entry(name.clone()).or_default().extend(
                        methods
                            .iter()
                            .filter(|method| !method.is_static)
                            .map(|method| method.name.clone()),
                    );
                    self.getters.extend(
                        methods
                            .iter()
                            .filter(|method| method.is_getter)
                            .map(|method| method.name.clone()),
                    );
                }
            }
        }
    }

    fn collect_exports(
        &mut self,
        files: &[(&DartFile, &[Comment])],
        libraries: &[Option<DartLibrary<'_>>],
    ) {
        for ((file, comments), library) in files.iter().zip(libraries) {
            let explicit = file_header_ns_mod(comments);
            let library = if explicit.is_some() { None } else { *library };
            let Some((ns, module)) =
                explicit.or_else(|| library.map(|lib| (lib.namespace(), "Library".to_owned())))
            else {
                continue;
            };
            let owner = (ns.clone(), module);
            self.exports.register(&owner, file);
            for decl in &file.decls {
                let DartDecl::Export {
                    uri,
                    combinators,
                    conditional,
                } = decl
                else {
                    continue;
                };
                if *conditional || uri.starts_with("dart:") || uri.is_empty() {
                    continue;
                }
                let target = if let Some(library) = library {
                    match library.import(uri, |package| self.library_packages.contains(package)) {
                        Ok(Some(target)) => (target, "Library".to_owned()),
                        _ => continue,
                    }
                } else {
                    resolve_export_uri(uri, &ns)
                };
                self.exports.add(owner.clone(), target, combinators);
            }
        }
    }

    fn collect_sealed_variants(&mut self, files: &[(&DartFile, &[Comment])]) {
        for (file, _) in files {
            let bases: BTreeSet<String> = file
                .decls
                .iter()
                .filter_map(|d| match d {
                    DartDecl::Class(c) if c.is_sealed || c.is_abstract => Some(c.name.clone()),
                    _ => None,
                })
                .collect();
            let sealed: BTreeSet<String> = file
                .decls
                .iter()
                .filter_map(|d| match d {
                    DartDecl::Class(c) if c.is_sealed => Some(c.name.clone()),
                    _ => None,
                })
                .collect();
            for decl in &file.decls {
                if let DartDecl::Class(sub) = decl {
                    let base = superclass_name(sub);
                    if let Some(parent) = base.as_ref().filter(|b| {
                        sealed.contains(*b)
                            || (bases.contains(*b) && self.vtable_family(b).is_none())
                    }) {
                        drop(self.sealed_parents.insert(sub.name.clone(), parent.clone()));
                    }
                    if let Some(parent) = base
                        .as_ref()
                        .filter(|b| bases.contains(*b) && self.vtable_family(b).is_none())
                    {
                        let mut fields: Vec<String> = self
                            .classes
                            .get(parent)
                            .map_or_default(|(_, p)| super::lower_forms::instance_field_names(p));
                        for f in sub.fields.iter().filter(|f| !f.is_static) {
                            if !fields.contains(&f.name) {
                                fields.push(f.name.clone());
                            }
                        }
                        drop(self.sealed_variants.insert(sub.name.clone(), fields));
                    }
                }
            }
        }
    }

    fn collect_getters_and_statics(&mut self) {
        let classes: Vec<DartClass> = self.classes.values().map(|(_, c)| c.clone()).collect();
        for cls in &classes {
            for m in &cls.methods {
                if m.is_getter {
                    let _ = self.getters.insert(m.name.clone());
                }
                if m.is_setter
                    && let Some(prop) = m.name.strip_prefix("set_")
                {
                    let _ = self.setters.insert(prop.to_owned());
                }
                // Instance methods are called directly from method copies ([FLAVOR-DART-SUBCLASS]).
                let separator = if m.is_static { "_" } else { "#" };
                {
                    let key = format!("{}{separator}{}", cls.name, m.name);
                    if m.is_static
                        && let Some(ret) = &m.return_type
                    {
                        drop(self.top_fn_returns.insert(key.clone(), ret.clone()));
                    }
                    drop(
                        self.static_sigs
                            .insert(key, params_to_static_sig(&m.params)),
                    );
                }
            }
        }
    }

    pub(super) fn effective_supertype<'a>(&self, class: &'a DartClass) -> Option<&'a DartType> {
        if let Some(sup) = class.superclass.as_ref() {
            return Some(sup);
        }
        if class.interfaces.len() == 1
            && let Some(iface @ DartType::Named { name, .. }) = class.interfaces.first()
            && !self.shared_class_names.contains(name)
            && let Some((_, target)) = self.classes.get(name)
            && target.is_abstract
            && !target.is_sealed
        {
            return Some(iface);
        }
        None
    }

    pub(super) fn effective_superclass_name(&self, class: &DartClass) -> Option<String> {
        match self.effective_supertype(class)? {
            DartType::Named { name, .. } => Some(name.clone()),
            DartType::Function { .. } | DartType::Nullable(_) => None,
        }
    }

    fn detect_cycles(&mut self) {
        let names: Vec<String> = self.classes.keys().cloned().collect();
        for start in names {
            let mut seen = BTreeSet::new();
            let mut cur = Some(start.clone());
            while let Some(name) = cur {
                if !seen.insert(name.clone()) {
                    let _ = self.cycles.insert(start);
                    break;
                }
                cur = self
                    .classes
                    .get(&name)
                    .and_then(|(_, c)| self.effective_superclass_name(c));
            }
        }
    }

    fn detect_stateless_variant(&mut self) {
        if let Some((_, cls)) = self.classes.get("Stateless") {
            self.stateless_fields = Some(super::lower_forms::instance_field_names(cls));
        }
    }

    fn collect_vtable_bases(&mut self) {
        let entries: Vec<(usize, DartClass)> = self.classes.values().cloned().collect();
        for (sub_file, sub) in &entries {
            if self.cycles.contains(&sub.name) || sub.is_abstract || sub.is_sealed {
                continue;
            }
            if widget_subclass_kind(self, &sub.name).is_some() || is_state_sub(sub) {
                continue;
            }
            let Some(root) = self.cross_file_abstract_root(&sub.name, *sub_file) else {
                continue;
            };
            if !self.vtable_bases.contains_key(&root) {
                let fields = self.inherited_fields(&root);
                let methods = self.inherited_methods(&root);
                drop(self.vtable_bases.insert(
                    root,
                    VtableBase {
                        fields,
                        methods,
                        nominal_runtime_type: true,
                        generic_members: false,
                    },
                ));
            }
        }
    }

    fn widen_vtable_bases(&mut self) {
        let roots: Vec<String> = self.vtable_bases.keys().cloned().collect();
        for root in roots {
            let fields = self.inherited_fields(&root);
            let methods = self.inherited_methods(&root);
            if let Some(base) = self.vtable_bases.get_mut(&root) {
                base.fields = fields;
                base.methods = methods;
            }
        }
    }

    fn mark_generic_members(&mut self) {
        let generic_roots: Vec<_> = self
            .classes
            .values()
            .filter(|(_, class)| {
                !class.type_params.is_empty() && !class.is_abstract && !class.is_sealed
            })
            .filter_map(|(_, class)| self.vtable_family(&class.name))
            .collect();
        for root in generic_roots {
            if let Some(base) = self.vtable_bases.get_mut(&root) {
                base.generic_members = true;
            }
        }
    }

    pub(super) fn has_nominal_runtime_type(&self, name: &str) -> bool {
        self.vtable_family(name)
            .and_then(|root| self.vtable_bases.get(&root))
            .is_some_and(|base| base.nominal_runtime_type)
    }

    pub(super) fn vtable_family(&self, class: &str) -> Option<String> {
        if self.vtable_bases.contains_key(class) {
            Some(class.to_owned())
        } else {
            self.vtable_root_of(class)
        }
    }

    fn cross_file_abstract_root(&self, class_name: &str, sub_file: usize) -> Option<String> {
        let mut cur = self
            .classes
            .get(class_name)
            .and_then(|(_, c)| self.effective_superclass_name(c));
        let mut root = None;
        while let Some(base_name) = cur {
            let (base_file, base) = self.classes.get(&base_name)?;
            if (base.is_abstract && !base.is_sealed)
                || (base.is_sealed && *base_file != sub_file)
                || (root.is_some() && !super::inherit_concrete::is_inheritable(base))
            {
                root = Some(base.name.clone());
            }
            cur = self.effective_superclass_name(base);
        }
        root
    }

    fn collect_ctors(&mut self) {
        let classes: Vec<DartClass> = self.classes.values().map(|(_, c)| c.clone()).collect();
        for class in &classes {
            if self.cycles.contains(&class.name) {
                continue;
            }
            let fields = self.inherited_fields(&class.name);
            self.collect_named_ctor_sigs(class, &fields);
            let sig = build_ctor_sig(class, &fields);
            if let Some(sub_ctor) = self.build_subclass_ctor(class, sig.as_ref()) {
                drop(self.subclass_ctors.insert(class.name.clone(), sub_ctor));
            } else if let Some(s) = sig {
                drop(self.ctors.insert(class.name.clone(), s));
            }
        }
    }

    fn collect_named_ctor_sigs(&mut self, cls: &DartClass, fields: &[DartField]) {
        for ctor in &cls.constructors {
            if let Some(named) = &ctor.named {
                let key = format!("{}_{named}", cls.name);
                drop(self.top_fn_returns.insert(
                    key.clone(),
                    DartType::Named {
                        name: cls.name.clone(),
                        args: Vec::new(),
                        pos: ctor.pos,
                    },
                ));
                let prepared = ctor
                    .redirect
                    .as_ref()
                    .and_then(|_| super::lower_factory::prepare_redirect(self, ctor).ok());
                let raw = prepared
                    .as_ref()
                    .map_or(ctor.params.as_slice(), |(_, params)| params);
                let resolved = resolve_ctor_params(raw, fields);
                drop(
                    self.static_sigs
                        .insert(key, params_to_static_sig(&resolved)),
                );
            } else if ctor.is_factory
                && ctor.body.is_some()
                && ctor.redirect.is_none()
                && !self.mutable_classes.contains(&cls.name)
            {
                let key = format!("{}_new", cls.name);
                let _ = self.factory_ctors.insert(cls.name.clone());
                drop(
                    self.static_sigs
                        .insert(key, params_to_static_sig(&ctor.params)),
                );
            }
        }
    }

    fn build_subclass_ctor(
        &self,
        class: &DartClass,
        sig: Option<&CtorSig>,
    ) -> Option<SubclassCtor> {
        if class.is_abstract || class.is_sealed || is_state_sub(class) {
            return None;
        }
        let is_widget = widget_subclass_kind(self, &class.name).is_some();
        if !is_widget
            && self.vtable_root_of(&class.name).is_none()
            && !self.vtable_bases.contains_key(&class.name)
        {
            return None;
        }
        let fields = self.inherited_fields(&class.name);
        let param_order: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
        let (positional, defaults) = sig.map_or_else(
            || (param_order.clone(), Vec::new()),
            |s| (s.positional.clone(), s.defaults.clone()),
        );
        Some(SubclassCtor {
            fn_name: format!("{}_new", class.name),
            param_order,
            positional,
            defaults: self.with_super_param_defaults(class, defaults),
            generic_vtable: !is_widget && !class.type_params.is_empty(),
        })
    }

    /// Return the root `vtable_bases` name if `class_name` descends from one.
    pub(super) fn vtable_root_of(&self, class_name: &str) -> Option<String> {
        if self.cycles.contains(class_name) {
            return None;
        }
        let mut cur = self
            .classes
            .get(class_name)
            .and_then(|(_, c)| self.effective_superclass_name(c));
        let mut found = None;
        while let Some(name) = cur {
            if self.vtable_bases.contains_key(&name) {
                found = Some(name.clone());
            }
            cur = self
                .classes
                .get(&name)
                .and_then(|(_, c)| self.effective_superclass_name(c));
        }
        found
    }

    /// Collect all non-static fields from root ancestor down to `class_name`.
    pub(super) fn inherited_fields(&self, class_name: &str) -> Vec<DartField> {
        let chain = self.instantiated_ancestors(class_name);
        let mut out: Vec<DartField> = Vec::new();
        for (cls, instance) in chain {
            for field in cls.fields.iter().filter(|f| !f.is_static) {
                if !out.iter().any(|existing| existing.name == field.name) {
                    out.push(self.sealed_widened_field(
                        super::generic_hierarchy::specialize_field(field.clone(), cls, &instance),
                    ));
                }
            }
        }
        out
    }

    /// Collect all non-static methods from root ancestor down to `class_name`
    /// (subclass overrides replace base methods of the same name).
    pub(super) fn inherited_methods(&self, class_name: &str) -> Vec<DartFn> {
        let chain = self.instantiated_ancestors(class_name);
        let mut out: Vec<DartFn> = Vec::new();
        for (cls, instance) in chain {
            for method in cls.methods.iter().filter(|m| !m.is_static) {
                let method = self.sealed_widened_method(
                    super::generic_hierarchy::specialize_method(method.clone(), cls, &instance),
                );
                if let Some(slot) = out.iter_mut().find(|m| m.name == method.name) {
                    *slot = method;
                } else {
                    out.push(method);
                }
            }
        }
        out
    }
}

fn is_state_sub(class: &DartClass) -> bool {
    super::state::state_base(class).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WidgetKind {
    Stateless,
    Stateful,
    Inherited,
}

pub(super) fn widget_subclass_kind(index: &ProjectIndex, class_name: &str) -> Option<WidgetKind> {
    let mut seen = BTreeSet::new();
    let mut cur = index
        .classes
        .get(class_name)
        .and_then(|(_, c)| superclass_name(c));
    while let Some(name) = cur {
        if name == "StatelessWidget" {
            return Some(WidgetKind::Stateless);
        }
        if name == "StatefulWidget" && index.classes.contains_key("StatefulWidget") {
            return Some(WidgetKind::Stateful);
        }
        if matches!(name.as_str(), "InheritedWidget" | "InheritedNotifier")
            && index.classes.contains_key("InheritedWidget")
        {
            return Some(WidgetKind::Inherited);
        }
        if !seen.insert(name.clone()) {
            return None;
        }
        cur = index
            .classes
            .get(&name)
            .and_then(|(_, c)| superclass_name(c));
    }
    None
}

pub(super) fn is_stateless_widget_sub(index: &ProjectIndex, class_name: &str) -> bool {
    widget_subclass_kind(index, class_name).is_some()
}

pub(super) fn build_ctor_sig(class: &DartClass, all_fields: &[DartField]) -> Option<CtorSig> {
    let ctor = class.constructors.iter().find(|c| c.named.is_none());
    if ctor.is_none() {
        let has_instance_fields = all_fields.iter().any(|field| !field.is_static);
        // A class with an instance method is constructible even when every
        // member beside it is static (#738).
        let static_only = !has_instance_fields
            && (class.fields.iter().any(|f| f.is_static)
                || class.methods.iter().any(|m| m.is_static))
            && class.methods.iter().all(|m| m.is_static);
        if class.is_abstract || class.is_sealed || !class.constructors.is_empty() || static_only {
            return None;
        }
    }
    let mut positional = Vec::new();
    let mut defaults = Vec::new();
    if let Some(ctor) = ctor {
        for p in &ctor.params {
            if !p.is_named {
                positional.push(p.name.clone());
            }
            if let Some(def) = &p.default {
                defaults.push((p.name.clone(), def.clone()));
            } else if (p.is_named || p.is_optional) && param_nullable_any(class, all_fields, p) {
                defaults.push((p.name.clone(), DartExpr::Null));
            }
        }
    }
    defaults.extend(
        all_fields
            .iter()
            .filter(|field| !field.is_static)
            // A Dart instance-field initializer cannot read `this`, so it is
            // evaluated afresh for each construction (#705, #728).
            .filter_map(|field| Some((field.name.clone(), field.init.clone()?))),
    );
    Some(CtorSig {
        positional,
        defaults,
    })
}

fn param_nullable_any(class: &DartClass, all_fields: &[DartField], param: &DartParam) -> bool {
    if param_is_nullable(class, param) {
        return true;
    }
    all_fields
        .iter()
        .find(|f| f.name == param.name)
        .and_then(|f| f.ty.as_ref())
        .is_some_and(|t| matches!(t, DartType::Nullable(_)))
}

fn file_header_ns_mod(comments: &[Comment]) -> Option<(String, String)> {
    let mut ns = None;
    let mut module = None;
    for comment in comments {
        let text = comment.text.trim_start_matches('/').trim();
        let Some(dir) = text.strip_prefix("osprey:") else {
            continue;
        };
        let dir = dir.trim();
        if let Some(v) = dir.strip_prefix("namespace=") {
            ns = Some(v.trim().to_owned());
        } else if let Some(v) = dir.strip_prefix("module=") {
            module = Some(v.trim().to_owned());
        }
    }
    Some((ns?, module?))
}

fn resolve_export_uri(uri: &str, current_ns: &str) -> (String, String) {
    let (pkg, stem) = super::lower_forms::split_dart_uri(uri);
    (pkg.unwrap_or(current_ns).to_owned(), pascal_case(stem))
}

/// Fills missing types on initializing parameters (`this.x`, `super.x`) from
/// the class's own and inherited fields (#718).
pub(super) fn resolve_ctor_params(params: &[DartParam], fields: &[DartField]) -> Vec<DartParam> {
    params
        .iter()
        .map(|p| {
            let mut cloned = p.clone();
            if cloned.ty.is_none() && cloned.initializes_field() {
                cloned.ty = fields
                    .iter()
                    .find(|f| !f.is_static && f.name == p.name)
                    .and_then(|f| f.ty.clone());
            }
            cloned
        })
        .collect()
}

fn params_to_static_sig(params: &[DartParam]) -> StaticCallSig {
    let entries = params
        .iter()
        .map(|p| {
            let default = p.default.clone().or_else(|| {
                ((p.is_named || p.is_optional)
                    && matches!(p.ty.as_ref(), Some(DartType::Nullable(_))))
                .then_some(DartExpr::Null)
            });
            (p.name.clone(), default, p.ty.clone())
        })
        .collect();
    StaticCallSig {
        positional: params.iter().filter(|param| !param.is_named).count(),
        params: entries,
    }
}
