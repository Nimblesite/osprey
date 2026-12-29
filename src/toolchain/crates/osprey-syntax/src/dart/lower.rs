//! Lowering from Dart CST to canonical `osprey_ast::Program`.
use super::ast::{
    DartClass, DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartParam, DartType, DartVar,
};
use super::hierarchy::ProjectIndex;
use super::token::Comment;
use crate::file_header::{identifier, Directives};
use crate::SyntaxError;
use osprey_ast::{
    DocComment, Expr, ImportDecl, ImportMember, ImportSelection, ImportTarget, NamespaceName,
    Parameter, Position, Program, Stmt, SymbolPath, TypeExpr, TypeParam, TypeVariant, Variance,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct LowerOutput {
    pub(super) program: Program,
    pub(super) errors: Vec<SyntaxError>,
    /// Whether the file throws or catches through the shared throw effect.
    pub(super) throws: bool,
    /// The types its slot locals have and no slot class holds yet.
    pub(super) missing_slots: super::local_slots::SlotTypes,
}

pub(super) fn lower_with_index<'a>(
    file: &'a DartFile,
    comments: &'a [Comment],
    project: Option<&'a ProjectIndex>,
    library: Option<super::library::DartLibrary<'a>>,
) -> LowerOutput {
    let mut lowerer = Lowerer::new(comments, project);
    lowerer.library = library;
    lowerer.slots.clone_from(&file.slots);
    lowerer.drained = project.map_or_default(|project| project.shows.drained(file));
    let program = lowerer.lower_file(file);
    LowerOutput {
        program,
        errors: lowerer.errors,
        throws: lowerer.raises_null_check,
        missing_slots: lowerer.missing_slots,
    }
}

#[derive(Debug, Clone)]
pub(super) struct CtorSig {
    pub(super) positional: Vec<String>,
    pub(super) defaults: Vec<(String, DartExpr)>,
}

#[derive(Clone, Default)]
pub(super) struct FnReturnFlags {
    /// Whether the function being lowered is declared to return `T?`.
    pub(super) nullable: bool,
    /// Whether the function being lowered is declared to return `void` / `Future<void>`.
    pub(super) void: bool,
    /// The type the function being lowered is declared to return, awaited.
    pub(super) wanted: Option<DartType>,
}

pub(super) struct Lowerer<'a> {
    comments: &'a [Comment],
    pub(super) library: Option<super::library::DartLibrary<'a>>,
    pub(super) project: Option<&'a ProjectIndex>,
    pub(super) errors: Vec<SyntaxError>,
    pub(super) namespace: Option<String>,
    /// The module this file declares, beside [`Self::namespace`].
    pub(super) module: Option<String>,
    pub(super) sealed_bases: BTreeMap<String, Vec<usize>>,
    pub(super) class_scope: Option<&'a DartClass>,
    pub(super) enum_names: BTreeSet<String>,
    pub(super) local_member_types: BTreeMap<(String, String), DartType>,
    pub(super) enum_scope: Option<(&'a str, &'a [String], &'a [DartFn])>,
    pub(super) static_modules: BTreeSet<String>,
    pub(super) local_top_getters: BTreeSet<String>,
    /// Import prefix aliases (`import '...' as alias;`) declared in this file.
    pub(super) import_aliases: BTreeSet<String>,
    /// The prefixes of `import 'dart:math' as p;` ([FLAVOR-DART-MATH]).
    pub(super) math_aliases: BTreeSet<String>,
    /// Whether `dart:math` is imported with no prefix.
    pub(super) math_unprefixed: bool,
    pub(super) ctors: BTreeMap<String, CtorSig>,
    pub(super) current_fields: BTreeSet<String>,
    pub(super) field_types: BTreeMap<String, DartType>,
    pub(super) vtable_receiver_type: Option<DartType>,
    pub(super) self_dispatch: Option<super::super_calls::SelfDispatch>,
    pub(super) type_scope: Vec<String>,
    pub(super) cascade_receiver: Option<String>,
    pub(super) bindings: BTreeMap<String, Option<DartType>>,
    pub(super) state_effect: Option<String>,
    pub(super) current_mutable: Option<super::mutable_store::MutableOwner>,
    pub(super) member_imports: BTreeSet<((String, String), String)>,
    pub(super) synth_seq: u32,
    /// Ordinal of the last synthetic temporary's site ([`Self::let_block`]).
    pub(super) temp_seq: u32,
    /// Functions a body's loops lowered to, emitted after the file's
    /// declarations ([FLAVOR-DART-IMPERATIVE]).
    pub(super) hoisted: Vec<Stmt>,
    /// Locals a closure writes, each with where it lives, innermost
    /// declaration winning ([FLAVOR-DART-LOCAL-CELLS]).
    pub(super) local_cells: BTreeMap<String, super::local_slots::LocalCell>,
    /// Every slot made so far, by the binding that holds it.
    pub(super) slot_cells: BTreeMap<String, super::local_slots::LocalCell>,
    /// What another name for the same collection would miss.
    pub(super) unseen: super::collection_aliases::Refused,
    /// The lazy calls that something asks for every item of at once.
    pub(super) drained: BTreeSet<super::lazy_code::Site>,
    /// For each `try` around this point, the locals its clauses bind anew.
    pub(super) thrown_past: Vec<Vec<(String, DartType)>>,
    /// The file's slot classes ([FLAVOR-DART-LOCAL-SLOTS]).
    pub(super) slots: super::local_slots::SlotClasses,
    pub(super) missing_slots: super::local_slots::SlotTypes,
    /// How many loops the code being lowered is inside.
    pub(super) loops: usize,
    /// Where slots are declared so far, as line and column.
    pub(super) slot_sites: BTreeSet<(u32, u32)>,
    /// Tagged classes whose `__dartTag_<C>` function this file already holds.
    pub(super) tag_functions: BTreeSet<String>,
    /// Statements hoisted out of assignment expressions (`x++`, `++x`, `a = b = c`)
    /// to run immediately before the enclosing statement.
    pub(super) pending: Option<super::pending::Pending>,
    /// Exception binders of the enclosing `catch` clauses, innermost last,
    /// for `rethrow` ([FLAVOR-DART-THROW]).
    pub(super) catching: Vec<String>,
    /// Return-type flags of the function currently being lowered.
    pub(super) fn_ret: FnReturnFlags,
    /// Name of the function currently being lowered (for extension sibling lookup).
    pub(super) current_fn_name: Option<String>,
    /// Whether this file uses `e!` ([FLAVOR-DART-NULL-CHECK]).
    pub(super) raises_null_check: bool,
    /// Whether this file declares more than one `State` subclass (so methods
    /// must be prefixed by class name to avoid top-level collisions).
    pub(super) multi_state_file: bool,
}

impl<'a> Lowerer<'a> {
    fn new(comments: &'a [Comment], project: Option<&'a ProjectIndex>) -> Self {
        Self {
            comments,
            library: None,
            project,
            errors: Vec::new(),
            namespace: None,
            module: None,
            sealed_bases: BTreeMap::new(),
            class_scope: None,
            enum_names: BTreeSet::new(),
            local_member_types: BTreeMap::new(),
            enum_scope: None,
            static_modules: BTreeSet::new(),
            local_top_getters: BTreeSet::new(),
            import_aliases: BTreeSet::new(),
            math_aliases: BTreeSet::new(),
            math_unprefixed: false,
            ctors: BTreeMap::new(),
            current_fields: BTreeSet::new(),
            field_types: BTreeMap::new(),
            vtable_receiver_type: None,
            self_dispatch: None,
            type_scope: Vec::new(),
            cascade_receiver: None,
            bindings: BTreeMap::new(),
            state_effect: None,
            current_mutable: None,
            member_imports: BTreeSet::new(),
            synth_seq: 0,
            temp_seq: 0,
            hoisted: Vec::new(),
            local_cells: BTreeMap::new(),
            slot_cells: BTreeMap::new(),
            unseen: super::collection_aliases::Refused::default(),
            drained: BTreeSet::new(),
            thrown_past: Vec::new(),
            slots: BTreeMap::new(),
            missing_slots: BTreeMap::new(),
            loops: 0,
            slot_sites: BTreeSet::new(),
            tag_functions: BTreeSet::new(),
            pending: None,
            catching: Vec::new(),
            fn_ret: FnReturnFlags::default(),
            current_fn_name: None,
            raises_null_check: false,
            multi_state_file: false,
        }
    }

    /// The imports of every member of another module this file uses.
    fn member_import_decls(&self) -> Vec<Stmt> {
        self.member_imports
            .iter()
            .map(|(module, member)| {
                let name = member.clone();
                let only = ImportSelection::Members(vec![ImportMember { name, alias: None }]);
                import_stmt(module.clone(), only, None, None)
            })
            .collect()
    }

    /// Whether other files of the project can name `name`.
    fn is_exported(&self, name: &str) -> bool {
        !name.starts_with('_')
            || super::field_rows::is_exported_private(name)
            || self
                .project
                .is_some_and(|index| index.lent_names.contains_key(name))
    }

    fn lower_file(&mut self, file: &'a DartFile) -> Program {
        let mut header = self.read_directives(file);
        self.find_unseen(file);
        self.index_declarations(file);

        let mut statements = Vec::new();
        for (idx, decl) in file.decls.iter().enumerate() {
            match decl {
                DartDecl::Library { name, pos } => {
                    if header.namespace.is_none() {
                        let ns = name.replace('.', "_");
                        if identifier(&ns) {
                            header.namespace = Some((ns.clone(), *pos));
                            self.namespace = Some(ns);
                        }
                    }
                }
                DartDecl::Import {
                    uri,
                    alias,
                    show,
                    pos,
                } => {
                    statements.extend(self.lower_import(uri, alias.as_deref(), show, *pos));
                }
                DartDecl::Export { .. }
                | DartDecl::Part { .. }
                | DartDecl::PartOf { .. }
                | DartDecl::Extension(_) => {}
                DartDecl::Unlowered { construct, pos } => {
                    drop(self.unlowered(construct, *pos));
                }
                DartDecl::Typedef {
                    name,
                    type_params,
                    target,
                    record,
                    pos,
                    start,
                } => {
                    let target = record.as_deref().ok_or(target);
                    let doc = self.doc_before(*start);
                    statements.push(self.lower_typedef(name, type_params, target, *pos, doc));
                }
                DartDecl::Enum {
                    name,
                    variants,
                    methods,
                    pos,
                    start,
                } => {
                    statements.extend(self.lower_enum(name, variants, *pos, *start));
                    statements.extend(self.lower_enum_members(name, variants, methods));
                }
                // A mixin's members are lowered into each class applying it.
                DartDecl::Class(class) if class.is_mixin || !class.constraints.is_empty() => {
                    if self.project.is_none() || class.methods.iter().any(|m| m.is_static) {
                        drop(self.unlowered("mixin declarations outside a project", class.pos));
                    }
                }
                DartDecl::Class(class) => self.with_class_scope(Some(class), |this| {
                    let scope = this.type_scope.len();
                    this.type_scope.extend(class.type_params.iter().cloned());
                    statements.extend(this.lower_redirecting_factories(class));
                    statements.extend(this.lower_initialized_constructor(class));
                    statements.extend(this.lower_constructor_bodies(class));
                    statements.extend(this.lower_value_functions(class));
                    if !this.is_sealed_subclass(class) {
                        statements.extend(this.lower_class(class, idx, file));
                    }
                    this.type_scope.truncate(scope);
                }),
                DartDecl::Function(func) => {
                    if let Some(stmt) = self.lower_function(func, None) {
                        statements.push(stmt);
                    }
                }
                DartDecl::Var(var) => {
                    self.lower_top_var(var, &mut statements);
                }
            }
        }

        self.finish_statements(file, &mut statements);
        if self.raises_null_check && self.library.is_none() {
            super::uncaught::wrap_dart_main(&mut statements);
        }
        let in_module = header.module.is_some();
        let module_doc = super::docs::leading_doc(self.comments, first_decl_start(file));
        let mut statements = header.module_contribution(
            statements,
            |name| self.is_exported(name),
            module_doc.filter(|_| in_module),
        );
        if self.library.is_some_and(|lib| lib.entry != Some(false)) && declares_main(file) {
            statements.extend(library_main_forwarder());
        }
        Program {
            statements: header.namespace_contribution(statements),
            doc: if in_module { None } else { self.file_doc(file) },
        }
    }

    /// Append the hoisted declarations, qualify module-named constructors
    /// and prepend the imports the lowered body needs.
    fn finish_statements(&mut self, file: &DartFile, statements: &mut Vec<Stmt>) {
        statements.append(&mut self.hoisted);
        self.qualify_module_constructors(statements);
        drop(statements.splice(0..0, self.member_import_decls()));
        drop(statements.splice(0..0, self.vtable_root_import_decls(file)));
        if self.project.is_some() {
            statements.insert(0, super::core_lib::core_lib_import());
        }
    }

    fn vtable_root_import_decls(&self, file: &DartFile) -> Vec<Stmt> {
        let Some(project) = self.project else {
            return Vec::new();
        };
        let mut seen: BTreeSet<(String, String, String)> = BTreeSet::new();
        let mut out = Vec::new();
        for decl in &file.decls {
            let DartDecl::Class(class) = decl else {
                continue;
            };
            let Some(root) = project.vtable_root_of(&class.name) else {
                continue;
            };
            let Some((ns, module)) = project.class_modules.get(&root) else {
                continue;
            };
            if self.namespace.as_deref() == Some(ns.as_str()) {
                continue;
            }
            if seen.insert((ns.clone(), module.clone(), root.clone())) {
                out.push(import_stmt(
                    (ns.clone(), module.clone()),
                    ImportSelection::Members(vec![ImportMember {
                        name: root,
                        alias: None,
                    }]),
                    None,
                    None,
                ));
            }
        }
        out
    }

    fn read_directives(&mut self, file: &DartFile) -> Directives {
        let first_start = first_decl_start(file);
        let mut header = Directives::default();
        for comment in self.comments {
            if comment.start >= first_start {
                break;
            }
            let text = comment.text.trim_start_matches('/').trim();
            let Some(directive) = text.strip_prefix("osprey:") else {
                continue;
            };
            if let Err(err) = header.directive(directive.trim(), comment.pos) {
                self.errors.push(err);
            }
        }
        if let Err(err) = header.check(Position { line: 1, column: 0 }) {
            self.errors.push(err);
        }
        if header.namespace.is_some() {
            self.library = None;
        } else if let Some(library) = self.library {
            let pos = Position { line: 1, column: 0 };
            header.namespace = Some((library.namespace(), pos));
            header.module = Some(("Library".to_owned(), pos));
        }
        self.namespace = header.namespace.as_ref().map(|(n, _)| n.clone());
        self.module = header.module.as_ref().map(|(m, _)| m.clone());
        header
    }

    fn index_local_getters(&mut self, owner: &str, methods: &[DartFn]) {
        for method in methods {
            if let Some(ret) = &method.return_type {
                drop(
                    self.local_member_types
                        .insert((owner.to_owned(), method.name.clone()), ret.clone()),
                );
            }
        }
    }

    fn index_local_class_members(&mut self, class: &DartClass) {
        for field in &class.fields {
            if let Some(ty) = &field.ty {
                drop(
                    self.local_member_types
                        .insert((class.name.clone(), field.name.clone()), ty.clone()),
                );
            }
        }
        let getters: Vec<&DartFn> = class.methods.iter().filter(|m| m.is_getter).collect();
        for method in getters {
            if let Some(ret) = &method.return_type {
                drop(
                    self.local_member_types
                        .insert((class.name.clone(), method.name.clone()), ret.clone()),
                );
            }
        }
    }

    fn index_declarations(&mut self, file: &DartFile) {
        let state_count = file
            .decls
            .iter()
            .filter(|d| matches!(d, DartDecl::Class(c) if super::state::state_base(c).is_some()))
            .count();
        self.multi_state_file = state_count > 1;
        if let Some(project) = self.project {
            for (name, sig) in &project.ctors {
                drop(self.ctors.insert(name.clone(), sig.clone()));
            }
        }
        for decl in &file.decls {
            if let DartDecl::Enum { name, methods, .. } = decl {
                let _ = self.enum_names.insert(name.clone());
                self.index_local_getters(name, methods);
            }
            if let DartDecl::Function(func) = decl
                && func.is_getter
            {
                let _ = self.local_top_getters.insert(func.name.clone());
            }
            if let DartDecl::Var(var) = decl
                && (!is_const_top_var(var) || self.is_mutable_static("", &var.name))
            {
                let _ = self.local_top_getters.insert(var.name.clone());
            }
            if let DartDecl::Class(class) = decl {
                self.index_local_class_members(class);
                if (class.is_sealed || class.is_abstract)
                    && !matches!(
                        class.name.as_str(),
                        "StatelessWidget"
                            | "StatefulWidget"
                            | "InheritedWidget"
                            | "InheritedNotifier"
                    )
                    && self
                        .project
                        .is_none_or(|index| index.vtable_family(&class.name).is_none())
                {
                    let _ = self.sealed_bases.entry(class.name.clone()).or_default();
                }
                if is_static_only_class(class) {
                    let _ = self.static_modules.insert(class.name.clone());
                }
                super::lower_forms::collect_class_static_getters(
                    class,
                    &mut self.local_top_getters,
                );
                self.register_ctor(class);
            }
        }
        for (idx, decl) in file.decls.iter().enumerate() {
            if let DartDecl::Class(class) = decl {
                self.index_local_class_members(class);
                if class.is_abstract {
                    continue;
                }
                if let Some(base) = superclass_name(class)
                    && let Some(subs) = self.sealed_bases.get_mut(&base)
                {
                    subs.push(idx);
                }
            }
        }
    }

    fn register_ctor(&mut self, class: &DartClass) {
        if let Some(sig) = super::hierarchy::build_ctor_sig(class, &class.fields) {
            drop(self.ctors.insert(class.name.clone(), sig));
        }
    }

    fn is_sealed_subclass(&self, class: &DartClass) -> bool {
        superclass_name(class).is_some_and(|base| self.sealed_bases.contains_key(&base))
    }

    pub(super) fn doc_before(&self, start: usize) -> Option<DocComment> {
        super::docs::doc_before(self.comments, start)
    }

    /// The doc block ending on the line above `line`: a field's own doc.
    pub(super) fn doc_above_line(&self, line: u32) -> Option<DocComment> {
        super::docs::doc_above_line(self.comments, line)
    }

    fn file_doc(&self, file: &DartFile) -> Option<DocComment> {
        let first = first_decl_start(file);
        if first == usize::MAX {
            return self.doc_before(usize::MAX);
        }
        None
    }

    fn lower_import(
        &mut self,
        uri: &str,
        alias: Option<&str>,
        show: &[String],
        pos: Position,
    ) -> Vec<Stmt> {
        if uri == "dart:ui" {
            let has_flutter_painting = self.project.is_some_and(|index| {
                index
                    .class_modules
                    .values()
                    .any(|(ns, m)| ns == "flutter" && m == "Painting")
            });
            if has_flutter_painting {
                if let Some(prefix) = alias {
                    let _ = self.import_aliases.insert(prefix.to_owned());
                }
                let selection = import_selection(show, alias);
                return vec![import_stmt(
                    ("flutter".to_owned(), "Painting".to_owned()),
                    selection,
                    alias,
                    Some(pos),
                )];
            }
            return Vec::new();
        }
        if uri == "dart:math" {
            self.note_math_import(alias);
            return Vec::new();
        }
        if uri.starts_with("dart:") {
            return Vec::new();
        }
        if let Some(prefix) = alias {
            let _ = self.import_aliases.insert(prefix.to_owned());
        }
        let has_package = |package: &str| {
            self.project
                .is_some_and(|index| index.library_packages.contains(package))
        };
        let resolved_result = match self.library {
            Some(lib) => lib.import(uri, has_package),
            None => super::library::DartLibrary::import_package(uri, has_package),
        };
        let resolved = match resolved_result {
            Ok(module) => module,
            Err(message) => {
                self.errors.push(SyntaxError {
                    message: message.to_owned(),
                    position: pos,
                });
                None
            }
        };
        let (namespace, stem) = if let Some(namespace) = resolved {
            (namespace, "Library".to_owned())
        } else {
            let (pkg, stem) = super::lower_forms::split_dart_uri(uri);
            if let Some(pkg) = pkg {
                (pkg.to_owned(), stem.to_owned())
            } else {
                let Some(ns) = self.namespace.clone() else {
                    self.errors.push(SyntaxError {
                        message: "a relative Dart import needs a `// osprey: namespace=` directive"
                            .to_owned(),
                        position: pos,
                    });
                    return Vec::new();
                };
                (ns, stem.to_owned())
            }
        };
        let mod_name = pascal_case(&stem);
        let root = (namespace, mod_name);
        if let Some(selections) = self
            .project
            .filter(|_| alias.is_none())
            .and_then(|project| project.exports.import_surface(&root, show, project))
        {
            return selections
                .into_iter()
                .map(|(module, selection)| {
                    // Only a selective import targeting `root` itself keeps `pos`;
                    // barrel re-exports and unqualified library imports are synthetic
                    // expansions and must not warn under a different library's name (#685).
                    let position = (!show.is_empty() && module == root).then_some(pos);
                    import_stmt(module, selection, None, position)
                })
                .collect();
        }
        vec![import_stmt(
            root,
            import_selection(show, alias),
            alias,
            Some(pos),
        )]
    }

    fn lower_typedef(
        &self,
        name: &str,
        type_params: &[String],
        target: Result<&[(String, DartType)], &DartType>,
        pos: Position,
        doc: Option<DocComment>,
    ) -> Stmt {
        let (variants, alias) = match target {
            Ok(fields) => (vec![self.record_variant(name, fields, pos)], None),
            Err(target) => (Vec::new(), Some(self.lower_type(target))),
        };
        Stmt::Type {
            name: name.to_owned(),
            type_params: lower_type_params(type_params),
            variants,
            alias,
            validation_func: None,
            opaque: false,
            doc,
            position: Some(pos),
        }
    }

    /// A record typedef's one variant ([FLAVOR-DART-RECORDS]).
    fn record_variant(
        &self,
        name: &str,
        fields: &[(String, DartType)],
        pos: Position,
    ) -> TypeVariant {
        let fields: Vec<super::ast::DartField> = fields
            .iter()
            .map(|(field, ty)| super::ast::DartField {
                is_static: false,
                is_final: true,
                is_late: false,
                name: field.clone(),
                ty: Some(ty.clone()),
                init: None,
                pos,
            })
            .collect();
        TypeVariant {
            name: name.to_owned(),
            fields: self.instance_type_fields(&fields, &[]),
        }
    }

    fn lower_enum(
        &self,
        name: &str,
        variants: &[String],
        pos: Position,
        start: usize,
    ) -> Vec<Stmt> {
        let type_variants: Vec<TypeVariant> = variants
            .iter()
            .map(|v| TypeVariant {
                name: enum_variant_name(name, v),
                fields: Vec::new(),
            })
            .collect();
        let ty_stmt = Stmt::Type {
            name: name.to_owned(),
            type_params: Vec::new(),
            variants: type_variants,
            alias: None,
            validation_func: None,
            opaque: false,
            doc: self.doc_before(start),
            position: Some(pos),
        };
        vec![ty_stmt]
    }

    pub(super) fn with_class_scope<T>(
        &mut self,
        class: Option<&'a DartClass>,
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(&mut self.class_scope, class);
        let value = lower(self);
        self.class_scope = previous;
        value
    }

    fn lower_class(&mut self, class: &'a DartClass, _idx: usize, file: &'a DartFile) -> Vec<Stmt> {
        if let Some(base) = super::state::state_base(class) {
            return self.lower_state_class(class, base.widget_type());
        }
        if let Some(stmts) = self.lower_hierarchy_class(class) {
            return stmts;
        }
        if self.is_mutable_class(&class.name) {
            return self.lower_mutable_class(class);
        }
        if let Some(sub_indices) = self.sealed_bases.get(&class.name).cloned()
            && !sub_indices.is_empty()
        {
            return self.lower_sealed_hierarchy(class, &sub_indices, file);
        }
        if is_static_only_class(class) {
            return self.lower_static_class(class);
        }
        let mut out = Vec::new();
        let mut fields = self.instance_type_fields(&class.fields, &class.type_params);
        if self.has_runtime_tag(&class.name) {
            fields.push(super::lower_runtime_type::runtime_type_field());
        }
        let variant_name = if class.is_abstract && fields.is_empty() {
            format!("{}__Abstract", class.name)
        } else {
            class.name.clone()
        };
        out.push(Stmt::Type {
            name: class.name.clone(),
            type_params: lower_type_params(&class.type_params),
            variants: vec![TypeVariant {
                name: variant_name,
                fields,
            }],
            alias: None,
            validation_func: None,
            opaque: false,
            doc: self.doc_before(class.start),
            position: Some(class.pos),
        });
        self.lower_class_members(class, &class.name, &mut out);
        out
    }

    fn lower_sealed_hierarchy(
        &mut self,
        base: &'a DartClass,
        sub_indices: &[usize],
        file: &'a DartFile,
    ) -> Vec<Stmt> {
        let base_fields: Vec<super::ast::DartField> = base
            .fields
            .iter()
            .filter(|f| !f.is_static)
            .cloned()
            .collect();
        let mut variants = Vec::new();
        let mut variant_field_names: Vec<(String, Vec<String>)> = Vec::new();
        let mut extra = Vec::new();
        for &sub_idx in sub_indices {
            if let Some(DartDecl::Class(sub)) = file.decls.get(sub_idx) {
                let mut combined = base_fields.clone();
                for f in sub.fields.iter().filter(|f| !f.is_static) {
                    if !combined.iter().any(|existing| existing.name == f.name) {
                        combined.push(f.clone());
                    }
                }
                let fields = self.instance_type_fields(&combined, &base.type_params);
                variant_field_names.push((
                    sub.name.clone(),
                    combined.iter().map(|f| f.name.clone()).collect(),
                ));
                variants.push(TypeVariant {
                    name: sub.name.clone(),
                    fields: fields.clone(),
                });
                extra.push(Stmt::Type {
                    name: format!("{}_Data", sub.name),
                    type_params: lower_type_params(&sub.type_params),
                    variants: vec![TypeVariant {
                        name: format!("{}_Data", sub.name),
                        fields,
                    }],
                    alias: None,
                    validation_func: None,
                    opaque: false,
                    doc: self.doc_before(sub.start),
                    position: Some(sub.pos),
                });
                self.with_class_scope(Some(sub), |this| {
                    this.lower_class_members(sub, &base.name, &mut extra);
                });
            }
        }
        let mut out = vec![Stmt::Type {
            name: base.name.clone(),
            type_params: lower_type_params(&base.type_params),
            variants,
            alias: None,
            validation_func: None,
            opaque: false,
            doc: self.doc_before(base.start),
            position: Some(base.pos),
        }];
        for field in &base_fields {
            let arms: Vec<osprey_ast::MatchArm> = variant_field_names
                .iter()
                .map(|(vname, fnames)| {
                    let sub_patterns = fnames
                        .iter()
                        .map(|fnm| {
                            if fnm == &field.name {
                                osprey_ast::Pattern::Binding(field.name.clone())
                            } else {
                                osprey_ast::Pattern::Wildcard
                            }
                        })
                        .collect();
                    osprey_ast::MatchArm {
                        pattern: osprey_ast::Pattern::Constructor {
                            name: vname.clone(),
                            fields: fnames.clone(),
                            sub_patterns,
                        },
                        body: Expr::Identifier(field.name.clone()),
                    }
                })
                .collect();
            out.push(super::lower_forms::plain_fn(
                format!("{}_{}", base.name, field.name),
                lower_type_params(&base.type_params),
                vec![super::lower_forms::param(
                    "this",
                    Some(TypeExpr::named(base.name.clone())),
                )],
                field.ty.as_ref().map(|t| self.lower_type(t)),
                Expr::Match {
                    value: Box::new(Expr::Identifier("this".to_owned())),
                    arms,
                },
                Some(field.pos),
            ));
        }
        self.with_class_scope(Some(base), |this| {
            this.lower_class_members(base, &base.name, &mut out);
        });
        out.extend(extra);
        out
    }

    fn lower_static_class(&mut self, class: &DartClass) -> Vec<Stmt> {
        let mut out = Vec::new();
        self.lower_class_static_members(class, &mut out);
        out
    }

    pub(super) fn lower_static_and_named_members(
        &mut self,
        class: &DartClass,
        owner_type: &str,
        out: &mut Vec<Stmt>,
    ) {
        // Named constructors & factory constructors become `ClassName_ctorName` (or `ClassName_new`).
        for ctor in &class.constructors {
            if let Some(named) = &ctor.named {
                if ctor.redirect.is_some()
                    || (ctor.is_factory && ctor.body.is_none())
                    || (!self.is_mutable_class(&class.name)
                        && (super::forwarding_factory::forwarded_call(class, ctor).is_some()
                            || self.project.is_some_and(|index| {
                                super::lower_init::builds_record_at_call(index, class, ctor)
                            })))
                {
                    continue;
                }
                out.push(self.lower_named_ctor(class, owner_type, ctor, named));
            } else if ctor.is_factory
                && ctor.body.is_some()
                && ctor.redirect.is_none()
                && !self.is_mutable_class(&class.name)
            {
                out.push(self.lower_named_ctor(class, owner_type, ctor, "new"));
            }
        }
        self.lower_class_static_members(class, out);
    }

    fn lower_named_ctor(
        &mut self,
        class: &DartClass,
        owner_type: &str,
        ctor: &super::ast::DartCtor,
        named: &str,
    ) -> Stmt {
        let all_fields = self.project.map_or_else(
            || {
                class
                    .fields
                    .iter()
                    .filter(|f| !f.is_static)
                    .cloned()
                    .collect()
            },
            |p| p.inherited_fields(&class.name),
        );
        let resolved_params = super::hierarchy::resolve_ctor_params(&ctor.params, &all_fields);
        let params: Vec<Parameter> = resolved_params
            .iter()
            .zip(&ctor.params)
            .map(|(resolved, original)| {
                let mut param = self.lower_param(resolved);
                if original.ty.is_none() {
                    param.ty = param.ty.take().map(super::synthetic_type);
                }
                param
            })
            .collect();
        let prev_bindings = self.install_parameter_types(&resolved_params);
        let lowered_body = if !ctor.is_factory && self.is_mutable_class(&class.name) {
            self.lower_mutable_ctor_body(class, ctor)
        } else if !ctor.is_factory {
            self.lower_plain_named_ctor_body(class, owner_type, ctor, &resolved_params)
        } else if let Some(body) = &ctor.body {
            self.lower_fn_body(body, false)
        } else {
            Expr::Identifier(owner_type.to_owned())
        };
        self.bindings = prev_bindings;
        Stmt::Function {
            name: format!("{}_{named}", class.name),
            type_params: lower_type_params(&class.type_params),
            parameters: params,
            return_type: Some(super::synthetic_named(owner_type.to_owned())),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: lowered_body,
            doc: None,
            position: Some(ctor.pos),
        }
    }

    fn lower_class_members(&mut self, class: &DartClass, owner_type: &str, out: &mut Vec<Stmt>) {
        self.lower_static_and_named_members(class, owner_type, out);
        let field_names: BTreeSet<String> = super::lower_forms::instance_field_names(class)
            .into_iter()
            .collect();
        for method in class.methods.iter().filter(|m| !m.is_static) {
            let old_types = self.install_field_types(&class.fields);
            let prev = std::mem::replace(&mut self.current_fields, field_names.clone());
            if let Some(stmt) = self.lower_instance_method(class, method) {
                out.push(stmt);
            } else if class.is_abstract && method.body.is_none() && method.is_getter {
                self.raises_null_check = true;
                let fn_name = if self.project.is_some_and(|p| p.scopes_members(&class.name)) {
                    super::plain_methods::member_fn_name(&class.name, &method.name)
                } else {
                    method.name.clone()
                };
                out.push(super::lower_forms::plain_fn(
                    fn_name,
                    lower_type_params(&class.type_params),
                    vec![super::lower_forms::param(
                        "this",
                        Some(TypeExpr::named(owner_type.to_owned())),
                    )],
                    method.return_type.as_ref().map(|t| self.lower_type(t)),
                    super::lower_forms::unfilled_call(),
                    Some(method.pos),
                ));
            }
            self.current_fields = prev;
            self.field_types = old_types;
        }
    }

    pub(super) fn lower_function(
        &mut self,
        func: &DartFn,
        self_type: Option<&str>,
    ) -> Option<Stmt> {
        let typed = self.receiver_typed_equality(self_type, func);
        let func = typed.as_ref().unwrap_or(func);
        let body = func.body.as_ref()?;
        let mut parameters = Vec::new();
        if let Some(ty_name) = self_type {
            parameters.push(Parameter {
                name: "this".to_owned(),
                ty: Some(super::synthetic_named(ty_name.to_owned())),
                inline_constraint: false,
            });
        }
        // A Dart signature's declared types are its API, which Effective Dart
        // asks for: the redundant-annotation analyser never flags them (#708).
        for p in &func.params {
            let mut parameter = self.lower_param(p);
            parameter.ty = parameter.ty.map(super::synthetic_type);
            parameters.push(parameter);
        }
        let is_never_return = func.type_params.is_empty()
            && matches!(
                func.return_type.as_ref(),
                Some(DartType::Named { name, args, .. }) if name == "Never" && args.is_empty()
            );
        let is_void = matches!(
            func.return_type.as_ref().map(awaited),
            Some(DartType::Named { name, .. }) if name == "void"
        );
        let return_type = if is_never_return {
            Some(super::synthetic_named("__dart_never"))
        } else {
            // A raw generic class (`Matcher get isNull`) is `Matcher<dynamic>`
            // in Dart: inference names the argument the body gives it.
            let lowered = func
                .return_type
                .as_ref()
                .filter(|t| !self.is_raw_generic_class(t))
                .map(|t| self.lower_type(t));
            lowered.map(super::synthetic_type)
        };
        let nullable = matches!(
            func.return_type.as_ref().map(awaited),
            Some(DartType::Nullable(_))
        );
        let wanted = func.return_type.as_ref().map(awaited).cloned();
        let previous = self.install_parameter_types(&func.params);
        let prev_fn = self.current_fn_name.replace(func.name.clone());
        let prev_void = std::mem::replace(&mut self.fn_ret.void, is_void);
        let prev_wanted = std::mem::replace(&mut self.fn_ret.wanted, wanted);
        let scope = self.type_scope.len();
        self.type_scope.extend(func.type_params.iter().cloned());
        let lowered_body = self.lower_fn_body(body, nullable);
        self.type_scope.truncate(scope);
        self.fn_ret.wanted = prev_wanted;
        self.fn_ret.void = prev_void;
        self.current_fn_name = prev_fn;
        self.bindings = previous;
        let lowered_body = self.bind_enum_cases(lowered_body, &parameters);
        let mut type_params = lower_type_params(&func.type_params);
        if is_never_return {
            type_params.extend(lower_type_params(&["__dart_never".to_owned()]));
        }
        Some(Stmt::Function {
            name: func.name.clone(),
            type_params,
            parameters,
            return_type,
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: lowered_body,
            doc: self.doc_before(func.start),
            position: Some(func.pos),
        })
    }

    pub(super) fn lower_param(&self, p: &DartParam) -> Parameter {
        Parameter {
            name: p.name.clone(),
            ty: p.ty.as_ref().map(|t| self.lower_type(t)),
            inline_constraint: false,
        }
    }

    pub(super) fn lower_static_field(
        &mut self,
        class_name: &str,
        field: &super::ast::DartField,
        out: &mut Vec<Stmt>,
    ) {
        if self.is_mutable_static(class_name, &field.name) {
            self.lower_mutable_static_field(class_name, field, out);
            return;
        }
        let Some(init) = &field.init else {
            return;
        };
        let value = self.lower_typed_value(init, field.ty.as_ref());
        let name = format!("{class_name}_{}", field.name);
        let ty = field.ty.as_ref().map(|t| self.lower_type(t));
        if is_const_dart_expr(init) {
            out.push(Stmt::Let {
                name,
                mutable: false,
                ty,
                value,
                doc: None,
                position: Some(field.pos),
            });
        } else {
            out.push(Stmt::Function {
                name,
                type_params: Vec::new(),
                parameters: Vec::new(),
                return_type: ty,
                effects: Vec::new(),
                effect_tail: None,
                effect_row_present: false,
                body: value,
                doc: None,
                position: Some(field.pos),
            });
        }
    }

    fn lower_top_var(&mut self, var: &DartVar, out: &mut Vec<Stmt>) {
        if self.is_mutable_static("", &var.name) {
            self.lower_mutable_top_var(var, out);
            return;
        }
        let value = var
            .init
            .as_ref()
            .map_or_else(super::nullable::null_expr, |init| {
                self.lower_typed_value(init, var.ty.as_ref())
            });
        out.push(if is_const_top_var(var) {
            Stmt::Let {
                name: var.name.clone(),
                mutable: false,
                ty: var.ty.as_ref().map(|t| self.lower_type(t)),
                value,
                doc: self.doc_before(var.start),
                position: Some(var.pos),
            }
        } else {
            Stmt::Function {
                name: var.name.clone(),
                type_params: Vec::new(),
                parameters: Vec::new(),
                return_type: var.ty.as_ref().map(|t| self.lower_type(t)),
                effects: Vec::new(),
                effect_tail: None,
                effect_row_present: false,
                body: value,
                doc: self.doc_before(var.start),
                position: Some(var.pos),
            }
        });
    }

    /// A function body; in a `T?` function every returned value is lifted.
    pub(super) fn lower_fn_body(&mut self, body: &DartFnBody, returns_nullable: bool) -> Expr {
        let outer = std::mem::replace(&mut self.fn_ret.nullable, returns_nullable);
        let lowered = match body {
            DartFnBody::Expr(expr) if self.fn_ret.void => {
                let pos = Position::default();
                self.lower_block(&[super::ast::DartStmt::Expr(expr.clone(), pos)], pos)
            }
            DartFnBody::Expr(expr) => self.lower_returned(expr),
            DartFnBody::Block(stmts, pos) => self.lower_block(stmts, *pos),
        };
        self.fn_ret.nullable = outer;
        lowered
    }

    /// A returned value, lifted into `T?` when the function returns `T?`
    /// ([FLAVOR-DART-NULLABLE]).
    pub(super) fn lower_returned(&mut self, expr: &DartExpr) -> Expr {
        let hint = self.expression_type_hint(expr);
        let wanted = self.fn_ret.wanted.clone();
        let typed = wanted
            .as_ref()
            .and_then(|ty| super::lower_context::typed_literal(expr, ty.non_nullable()));
        let expr = typed.as_ref().unwrap_or(expr);
        let value = self
            .lower_fallback_at(expr, wanted.as_ref())
            .unwrap_or_else(|| {
                let double = super::numbers::takes_double(wanted.as_ref());
                self.lower_numeric_arg(expr, double)
            });
        if !self.fn_ret.nullable || matches!(expr, DartExpr::Null) {
            return value;
        }
        super::nullable::lift(value, hint.as_ref())
    }

    fn lower_plain_named_ctor_body(
        &mut self,
        class: &DartClass,
        _owner_type: &str,
        ctor: &super::ast::DartCtor,
        resolved_params: &[DartParam],
    ) -> Expr {
        let mut built = self
            .computed_fields_within(&class.name, ctor)
            .unwrap_or_default();
        let init_map: BTreeMap<&str, &DartExpr> = ctor
            .initializers
            .iter()
            .filter_map(super::lower_init::field_initializer)
            .collect();
        let all_fields = self.project.map_or_else(
            || {
                class
                    .fields
                    .iter()
                    .filter(|f| !f.is_static)
                    .cloned()
                    .collect()
            },
            |p| p.inherited_fields(&class.name),
        );
        let mut assignments = Vec::new();
        for field in &all_fields {
            let val = if let Some(computed) = built.take(&field.name) {
                computed
            } else if let Some(init_expr) = init_map.get(field.name.as_str()) {
                self.lower_typed_value(init_expr, field.ty.as_ref())
            } else if resolved_params.iter().any(|p| p.name == field.name) {
                Expr::Identifier(field.name.clone())
            } else if let Some(init_expr) = &field.init {
                self.lower_typed_value(init_expr, field.ty.as_ref())
            } else {
                self.ctor_default_for_type(field.ty.as_ref(), ctor.pos)
            };
            assignments.push(osprey_ast::FieldAssignment {
                name: field.name.clone(),
                value: val,
            });
        }
        if let Some(tag) = self.runtime_tag_assignment(&class.name) {
            assignments.push(tag);
        }
        let object = match &ctor.body {
            Some(body) => {
                self.lower_plain_ctor_with_body(class, ctor, &assignments, &all_fields, body)
            }
            None => Expr::TypeConstructor {
                name: class.name.clone(),
                type_args: Vec::new(),
                fields: assignments,
            },
        };
        super::lower_expr::finish_block(built.ran, Some(object), ctor.pos)
    }

    pub(super) fn lower_plain_ctor_with_body(
        &mut self,
        class: &DartClass,
        ctor: &super::ast::DartCtor,
        assignments: &[osprey_ast::FieldAssignment],
        all_fields: &[super::ast::DartField],
        body: &DartFnBody,
    ) -> Expr {
        let mut stmts: Vec<Stmt> = Vec::new();
        let mut field_bindings: Vec<(String, Option<DartType>)> = Vec::new();
        for a in assignments {
            if a.name != super::lower_runtime_type::TYPE_NAME {
                stmts.push(Stmt::Let {
                    name: a.name.clone(),
                    mutable: false,
                    ty: None,
                    value: a.value.clone(),
                    doc: None,
                    position: Some(ctor.pos),
                });
                let fty = all_fields
                    .iter()
                    .find(|f| f.name == a.name)
                    .and_then(|f| f.ty.clone());
                field_bindings.push((a.name.clone(), fty));
            }
        }
        let init_record = Expr::TypeConstructor {
            name: class.name.clone(),
            type_args: Vec::new(),
            fields: assignments
                .iter()
                .map(|a| osprey_ast::FieldAssignment {
                    name: a.name.clone(),
                    value: if a.name == super::lower_runtime_type::TYPE_NAME {
                        a.value.clone()
                    } else {
                        Expr::Identifier(a.name.clone())
                    },
                })
                .collect(),
        };
        stmts.push(Stmt::Let {
            name: "this".to_owned(),
            mutable: false,
            ty: None,
            value: init_record,
            doc: None,
            position: Some(ctor.pos),
        });
        let saved_bindings = self.bindings.clone();
        for (fname, fty) in field_bindings {
            drop(self.bindings.insert(fname, fty));
        }
        drop(self.bindings.insert(
            "this".to_owned(),
            Some(DartType::Named {
                name: class.name.clone(),
                args: Vec::new(),
                pos: ctor.pos,
            }),
        ));
        let prev_void = std::mem::replace(&mut self.fn_ret.void, true);
        let body_stmts_expr = match body {
            DartFnBody::Block(body_stmts, bpos) => self.with_plain_dispatch(class, |this| {
                this.lower_stmts_into(body_stmts, stmts, *bpos)
            }),
            DartFnBody::Expr(expr) => {
                let lowered = self.with_plain_dispatch(class, |this| this.lower_expr(expr));
                stmts.push(Stmt::Let {
                    name: "_".to_owned(),
                    mutable: false,
                    ty: None,
                    value: lowered,
                    doc: None,
                    position: Some(ctor.pos),
                });
                Expr::Block {
                    statements: stmts,
                    value: None,
                    position: Some(ctor.pos),
                }
            }
        };
        self.fn_ret.void = prev_void;
        self.bindings = saved_bindings;
        // Answering `this` keeps the binding used ([FLAVOR-DART-CONSTRUCTOR-BODY]).
        wrap_ctor_body_result(
            body_stmts_expr,
            Expr::Identifier("this".to_owned()),
            ctor.pos,
        )
    }

    pub(super) fn type_string(&self, ty: &DartType) -> String {
        let widened = self.sealed_widened(ty);
        let padded = self
            .project
            .map_or_else(|| widened.clone(), |p| p.pad_raw_generics(&widened));
        dart_type_string(&self.qualify_module_types(&padded))
    }

    pub(super) fn lower_type(&self, ty: &DartType) -> TypeExpr {
        let widened = self.sealed_widened(ty);
        let lowered = dart_lower_type(&self.qualify_module_types(&widened));
        self.pad_raw_generic_type(&widened, lowered)
    }

    fn is_raw_generic_class(&self, ty: &DartType) -> bool {
        matches!(ty, DartType::Named { name, args, .. } if args.is_empty()
            && self.project.and_then(|p| p.classes.get(name))
                .is_some_and(|(_, class)| !class.type_params.is_empty()))
    }

    fn pad_raw_generic_type(&self, ty: &DartType, mut te: TypeExpr) -> TypeExpr {
        match awaited(ty) {
            DartType::Named { name, args, .. } if args.is_empty() => {
                if matches!(
                    name.as_str(),
                    "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap"
                ) {
                    te.generic_params = vec![TypeExpr::named("string"), TypeExpr::named("any")];
                } else if let Some((_, cls)) = self.project.and_then(|p| p.classes.get(name))
                    && !cls.type_params.is_empty()
                {
                    te.generic_params = (0..cls.type_params.len())
                        .map(|_| TypeExpr::named("any"))
                        .collect();
                }
            }
            DartType::Named { name, args, .. }
                if matches!(
                    name.as_str(),
                    "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap"
                ) && args.len() == 2 =>
            {
                if let (Some(val_arg), Some(val_slot)) = (args.get(1), te.generic_params.get_mut(1))
                {
                    let owned = std::mem::replace(val_slot, TypeExpr::named("any"));
                    *val_slot = self.pad_raw_generic_type(val_arg, owned);
                }
            }
            DartType::Named { args, .. } => {
                te.generic_params = args
                    .iter()
                    .zip(te.generic_params)
                    .map(|(arg, lowered)| self.pad_raw_generic_type(arg, lowered))
                    .collect();
            }
            DartType::Nullable(inner) => {
                if let Some(first) = te.generic_params.first_mut() {
                    let owned = std::mem::replace(first, TypeExpr::named("Unit"));
                    *first = self.pad_raw_generic_type(inner, owned);
                }
            }
            DartType::Function { params, ret, .. } => {
                te.parameter_types = params
                    .iter()
                    .zip(te.parameter_types)
                    .map(|(p, lowered)| self.pad_raw_generic_type(p, lowered))
                    .collect();
                if let Some(ret_box) = te.return_type.take() {
                    te.return_type = Some(Box::new(self.pad_raw_generic_type(ret, *ret_box)));
                }
            }
        }
        te
    }

    fn sealed_widened(&self, ty: &DartType) -> DartType {
        self.project
            .map_or_else(|| ty.clone(), |project| project.sealed_widened(ty))
    }
}

fn import_stmt(
    (namespace, module): (String, String),
    selection: ImportSelection,
    alias: Option<&str>,
    position: Option<Position>,
) -> Stmt {
    Stmt::Import(ImportDecl {
        target: ImportTarget {
            namespace: NamespaceName::Identifier(namespace),
            path: SymbolPath::single(module),
        },
        alias: alias.map(str::to_owned),
        selection,
        position,
    })
}

pub(super) fn dart_type_string(ty: &DartType) -> String {
    match awaited(ty) {
        DartType::Named { name, args, .. } => {
            let mapped = map_primitive(name);
            if mapped == "Map" {
                let val = args
                    .get(1)
                    .map_or_else(|| "any".to_owned(), dart_type_string);
                return format!("{mapped}<string, {val}>");
            }
            if args.is_empty() {
                mapped.to_owned()
            } else {
                let rendered: Vec<String> = args.iter().map(dart_type_string).collect();
                format!("{mapped}<{}>", rendered.join(", "))
            }
        }
        DartType::Function { params, ret, .. } => {
            let rendered: Vec<String> = params.iter().map(dart_type_string).collect();
            format!("fn({}) -> {}", rendered.join(", "), dart_type_string(ret))
        }
        DartType::Nullable(inner) => format!("Option<{}>", dart_type_string(inner)),
    }
}

/// `Future<T>` and `FutureOr<T>` are `T` ([FLAVOR-DART-ASYNC]): an awaited
/// value is already there.
pub(super) fn awaited(ty: &DartType) -> &DartType {
    match ty {
        DartType::Named { name, args, .. }
            if matches!(name.as_str(), "Future" | "FutureOr" | "SynchronousFuture") =>
        {
            match args.as_slice() {
                [inner] => awaited(inner),
                _ => ty,
            }
        }
        other => other,
    }
}

pub(super) fn dart_lower_type(ty: &DartType) -> TypeExpr {
    match awaited(ty) {
        DartType::Named {
            name, args, pos, ..
        } => {
            let mapped = map_primitive(name);
            let mut te = TypeExpr::named(mapped);
            if mapped == "Map" {
                let val = args
                    .get(1)
                    .map_or_else(|| TypeExpr::named("any"), dart_lower_type);
                te.generic_params = vec![TypeExpr::named("string"), val];
            } else {
                te.generic_params = args.iter().map(dart_lower_type).collect();
            }
            te.position = Some(*pos);
            te
        }
        DartType::Function {
            params, ret, pos, ..
        } => {
            let mut te = TypeExpr::named("fn");
            te.is_function = true;
            te.parameter_types = params.iter().map(dart_lower_type).collect();
            te.return_type = Some(Box::new(dart_lower_type(ret)));
            te.position = Some(*pos);
            te
        }
        DartType::Nullable(inner) => {
            let mut te = TypeExpr::named("Option");
            te.generic_params = vec![dart_lower_type(inner)];
            te
        }
    }
}

fn map_primitive(name: &str) -> &str {
    match name {
        "int" => "int",
        "double" | "num" => "float",
        "String" | "Symbol" | "StackTrace" => "string",
        "bool" => "bool",
        "void" => "Unit",
        "Set" | "Iterable" => "List",
        "HashMap" | "LinkedHashMap" | "SplayTreeMap" => "Map",
        "Object" | "dynamic" | "Never" => "any",
        other => other,
    }
}

/// The variant an enum's case is: named as Dart shows it, so its value reads
/// `Hue.red` wherever it is held ([FLAVOR-DART-SHOW]).
pub(super) fn enum_variant_name(enum_name: &str, variant: &str) -> String {
    format!("{enum_name}.{variant}")
}

/// Where the file's first written declaration starts: everything above it is
/// the header. A slot class is given to the file, not written in it, so it
/// starts nowhere ([FLAVOR-DART-LOCAL-SLOTS]).
fn first_decl_start(file: &DartFile) -> usize {
    file.decls
        .iter()
        .filter_map(|d| match d {
            DartDecl::Enum { start, .. } | DartDecl::Typedef { start, .. } => Some(*start),
            DartDecl::Class(c) if file.slots.values().any(|slot| *slot == c.name) => None,
            DartDecl::Class(c) => Some(c.start),
            DartDecl::Function(f) => Some(f.start),
            DartDecl::Var(v) => Some(v.start),
            _ => None,
        })
        .min()
        .unwrap_or(usize::MAX)
}

pub(super) fn superclass_name(class: &DartClass) -> Option<String> {
    match class.superclass.as_ref()? {
        DartType::Named { name, .. } => Some(name.clone()),
        DartType::Function { .. } | DartType::Nullable(_) => None,
    }
}

pub(super) fn is_static_only_class(class: &DartClass) -> bool {
    !class.is_sealed
        && !class.is_abstract
        && class.superclass.is_none()
        && class.constructors.is_empty()
        && (!class.fields.is_empty() || !class.methods.is_empty())
        && class.fields.iter().all(|f| f.is_static)
        && class.methods.iter().all(|m| m.is_static)
}

pub(super) fn lower_type_params(params: &[String]) -> Vec<TypeParam> {
    params
        .iter()
        .map(|name| TypeParam {
            name: name.clone(),
            variance: Variance::Invariant,
        })
        .collect()
}

pub(super) fn pascal_case(stem: &str) -> String {
    stem.split(|ch: char| !ch.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let first = chars.next().into_iter().flat_map(char::to_uppercase);
            first.chain(chars).collect::<String>()
        })
        .collect()
}

/// Whether `param` is declared `T?`, directly or through the field a
/// `this.field` parameter initialises ([FLAVOR-DART-NULLABLE]).
pub(super) fn param_is_nullable(class: &DartClass, param: &DartParam) -> bool {
    let declared = param.ty.as_ref().or_else(|| {
        class
            .fields
            .iter()
            .find(|f| !f.is_static && f.name == param.name)
            .and_then(|f| f.ty.as_ref())
    });
    matches!(declared, Some(DartType::Nullable(_)))
}

/// Whether a top-level Dart variable's initializer is a literal that Osprey's
/// module `let` accepts directly; runtime initializers
/// lower as 0-arg functions so they evaluate without violating module constant rules.
pub(super) fn is_const_top_var(var: &DartVar) -> bool {
    var.init.as_ref().is_none_or(is_const_dart_expr)
}

pub(super) fn is_const_dart_expr(expr: &DartExpr) -> bool {
    match expr {
        DartExpr::Int(_) | DartExpr::Float(_) | DartExpr::Bool(_) | DartExpr::Str(_) => true,
        // Arithmetic performs `Arith`, so a binding holding it is a runtime one
        // the entry's handler closures cannot capture: it lowers as a function.
        DartExpr::Unary { operand, .. } => is_const_dart_expr(operand),
        _ => false,
    }
}

/// Whether `file` declares a top-level `main`.
fn declares_main(file: &DartFile) -> bool {
    file.decls
        .iter()
        .any(|d| matches!(d, DartDecl::Function(f) if f.name == "main"))
}

/// The program entry that forwards to a library's own `main`.
fn library_main_forwarder() -> Vec<Stmt> {
    crate::parse_program_with_flavor("fn main() = Library::main()\n", crate::Flavor::Default)
        .program
        .statements
}

fn import_selection(show: &[String], alias: Option<&str>) -> ImportSelection {
    if !show.is_empty() {
        ImportSelection::Members(
            show.iter()
                .map(|name| ImportMember {
                    name: name.clone(),
                    alias: None,
                })
                .collect(),
        )
    } else if alias.is_some() {
        ImportSelection::Whole
    } else {
        ImportSelection::Wildcard
    }
}

fn wrap_ctor_body_result(body_stmts_expr: Expr, result: Expr, pos: Position) -> Expr {
    match body_stmts_expr {
        Expr::Block {
            mut statements,
            value,
            position,
        } => {
            if let Some(v) = value {
                statements.push(Stmt::Let {
                    name: "_".to_owned(),
                    mutable: false,
                    ty: None,
                    value: *v,
                    doc: None,
                    position: Some(pos),
                });
            }
            Expr::Block {
                statements,
                value: Some(Box::new(result)),
                position,
            }
        }
        other => Expr::Block {
            statements: vec![Stmt::Let {
                name: "_".to_owned(),
                mutable: false,
                ty: None,
                value: other,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(result)),
            position: Some(pos),
        },
    }
}
