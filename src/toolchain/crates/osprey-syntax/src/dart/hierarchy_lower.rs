//! AST lowering for cross-file Dart class hierarchies, vtable bases, and
//! Flutter `StatelessWidget` subclasses ([FLAVOR-DART-SUBCLASS]).
use super::ast::{DartArg, DartClass, DartField, DartFn, DartType};
use super::hierarchy::{widget_subclass_kind, ProjectIndex, VtableBase, WidgetKind};
use super::lower::{dart_lower_type, dart_type_string, lower_type_params, Lowerer};
use osprey_ast::{
    Expr, FieldAssignment, Parameter, Position, Stmt, TypeExpr, TypeField, TypeParam, TypeVariant,
};
use std::collections::{BTreeMap, BTreeSet};

impl Lowerer<'_> {
    /// Lower a constructor call to a cross-file subclass (`Dog(...)` -> `Dog_new(...)`).
    pub(super) fn lower_subclass_ctor_call(
        &mut self,
        name: &str,
        type_args: &[DartType],
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let ctor = self.project?.subclass_ctors.get(name)?.clone();
        let field_tys: BTreeMap<String, DartType> = self
            .project?
            .inherited_fields(name)
            .into_iter()
            .filter_map(|f| Some((f.name, f.ty?)))
            .collect();
        let mut by_name: BTreeMap<String, Expr> = BTreeMap::new();
        let mut pos_idx = 0;
        for arg in args {
            let key = if let Some(n) = &arg.name {
                n.clone()
            } else if let Some(n) = ctor.positional.get(pos_idx) {
                pos_idx += 1;
                n.clone()
            } else {
                pos_idx += 1;
                format!("_{pos_idx}")
            };
            let val = self.lower_typed_value(&arg.value, field_tys.get(&key));
            drop(by_name.insert(key, val));
        }
        for (def_name, def_expr) in &ctor.defaults {
            if !by_name.contains_key(def_name) {
                let field_ty = field_tys.get(def_name);
                if matches!(def_expr, super::ast::DartExpr::Null)
                    && field_ty.is_some_and(|t| !matches!(t, DartType::Nullable(_)))
                {
                    continue;
                }
                let val = self.lower_typed_value(def_expr, field_ty);
                drop(by_name.insert(def_name.clone(), val));
            }
        }
        let mut ordered: Vec<Expr> = ctor
            .param_order
            .iter()
            .map(|p| {
                by_name
                    .remove(p)
                    .unwrap_or_else(|| self.omitted_field_default(field_tys.get(p), pos))
            })
            .collect();
        let forwarded = self
            .project?
            .receiver_witnesses
            .get(name)
            .and_then(|targets| {
                (0..targets.len())
                    .map(|slot| by_name.remove(&super::receiver_witness::witness_field(slot)))
                    .collect::<Option<Vec<_>>>()
            });
        ordered.extend(
            forwarded.unwrap_or_else(|| self.receiver_witness_arguments(name, type_args, pos)),
        );
        let function = Expr::Identifier(ctor.fn_name);
        let function = if ctor.generic_vtable && !type_args.is_empty() {
            Expr::TypeApply {
                function: Box::new(function),
                type_args: type_args.iter().map(|ty| self.lower_type(ty)).collect(),
                position: Some(pos),
            }
        } else {
            function
        };
        Some(Expr::Call {
            function: Box::new(function),
            arguments: ordered,
            named_arguments: Vec::new(),
        })
    }

    fn omitted_field_default(&mut self, ty: Option<&DartType>, pos: Position) -> Expr {
        let Some(ty) = ty else {
            return super::nullable::null_expr();
        };
        match ty {
            DartType::Nullable(_) => super::nullable::null_expr(),
            DartType::Named { name, .. } => match name.as_str() {
                "int" => Expr::Integer(0),
                "double" | "num" => Expr::Float(0.0),
                "bool" => Expr::Bool(false),
                "String" | "Symbol" | "StackTrace" => Expr::Str(String::new()),
                "List" | "Iterable" | "Set" => Expr::List(Vec::new(), Some(pos)),
                "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap" => Expr::Map(Vec::new()),
                "void" => Expr::Block {
                    statements: Vec::new(),
                    value: None,
                    position: Some(pos),
                },
                _ => {
                    self.raises_null_check = true;
                    Expr::Call {
                        function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                            super::nullable::UNFILLED_PATH,
                        ))),
                        arguments: Vec::new(),
                        named_arguments: Vec::new(),
                    }
                }
            },
            DartType::Function { .. } => {
                self.raises_null_check = true;
                Expr::Call {
                    function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                        super::nullable::UNFILLED_PATH,
                    ))),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                }
            }
        }
    }

    /// Try lowering `class` via the cross-file hierarchy index. Returns `None`
    /// when standard single-file class lowering should handle `class`.
    pub(super) fn lower_hierarchy_class(&mut self, class: &DartClass) -> Option<Vec<Stmt>> {
        let index = self.project?;
        if index.cycles.contains(&class.name) {
            self.errors.push(crate::SyntaxError {
                message: format!("cyclic inheritance involving class `{}`", class.name),
                position: class.pos,
            });
            return Some(Vec::new());
        }
        if let Some(vbase) = index.vtable_bases.get(&class.name) {
            return Some(self.lower_vtable_base(class, vbase));
        }
        if !class.is_abstract
            && !class.is_sealed
            && let Some(kind) = widget_subclass_kind(index, &class.name)
        {
            return Some(self.lower_widget_subclass(class, kind, index));
        }
        if class.is_abstract
            && !class.is_sealed
            && let Some(root) = index.vtable_root_of(&class.name)
        {
            return Some(self.lower_vtable_intermediate_abstract(class, &root, index));
        }
        if !class.is_abstract
            && !class.is_sealed
            && let Some(root) = index.vtable_root_of(&class.name)
        {
            return Some(self.lower_vtable_subclass(class, &root, index));
        }
        None
    }

    fn lower_vtable_intermediate_abstract(
        &mut self,
        class: &DartClass,
        root: &str,
        index: &ProjectIndex,
    ) -> Vec<Stmt> {
        let type_params = lower_type_params(&class.type_params);
        let root_type = index
            .instantiated_ancestors(&class.name)
            .into_iter()
            .find(|(base, _)| base.name == root)
            .map_or_else(|| TypeExpr::named(root), |(_, inst)| dart_lower_type(&inst));
        let mut out = vec![type_alias_stmt(&class.name, root_type, &type_params, class.pos)];
        self.lower_class_static_members(class, &mut out);
        out
    }

    fn lower_vtable_base(&mut self, class: &DartClass, vbase: &VtableBase) -> Vec<Stmt> {
        let mut fields = fields_to_type_fields(&vbase.fields, &class.type_params, self.project);
        if vbase.nominal_runtime_type {
            fields.push(super::lower_runtime_type::runtime_type_field());
        }
        if let Some(index) = self.project {
            fields.extend(
                index
                    .family_slots(&class.name)
                    .iter()
                    .map(|slot| slot.type_field(index, &class.name)),
            );
        }
        for method in &vbase.methods {
            fields.push(TypeField {
                name: method.name.clone(),
                ty: method_fn_type_string(method),
                constraint: None,
                effects: super::field_rows::method_closes_row(method, &class.type_params)
                    .then(Vec::new),
            });
        }
        let mut out = vec![Stmt::Type {
            name: class.name.clone(),
            type_params: lower_type_params(&class.type_params),
            variants: vec![TypeVariant {
                name: class.name.clone(),
                fields,
            }],
            alias: None,
            validation_func: None,
            opaque: false,
            doc: None,
            position: Some(class.pos),
        }];
        if !class.is_abstract
            && !class.is_sealed
            && let Some(index) = self.project
        {
            self.emit_vtable_concrete_body(class, &class.name, index, false, &mut out);
        }
        self.lower_class_static_members(class, &mut out);
        out
    }

    fn lower_vtable_subclass(
        &mut self,
        class: &DartClass,
        root: &str,
        index: &ProjectIndex,
    ) -> Vec<Stmt> {
        let mut out = Vec::new();
        self.emit_vtable_concrete_body(class, root, index, true, &mut out);
        self.lower_class_static_members(class, &mut out);
        out
    }

    fn emit_vtable_concrete_body(
        &mut self,
        class: &DartClass,
        root: &str,
        index: &ProjectIndex,
        emit_alias: bool,
        out: &mut Vec<Stmt>,
    ) {
        let mut fields = index.inherited_fields(&class.name);
        fields.extend(index.receiver_witness_fields(class));
        let methods = index.inherited_methods(&class.name);
        let type_params = lower_type_params(&class.type_params);
        let class_type = super::generic_hierarchy::declared_instance(class);
        let mut receiver = dart_lower_type(&class_type);
        receiver.name = format!("{}_Fields", class.name);
        let ancestor = index
            .instantiated_ancestors(&class.name)
            .into_iter()
            .find(|(base, _)| base.name == root);
        let Some((base, instance)) = ancestor else {
            self.errors.push(crate::SyntaxError {
                message: format!(
                    "Dart flavor: could not instantiate {root} for {}",
                    class.name
                ),
                position: class.pos,
            });
            return;
        };
        let root_type = dart_lower_type(&instance);
        let cells = super::cells::Cells::of(index, class, &fields);
        let record_fields = cells.as_ref().map_or(&fields, |cells| &cells.record_fields);
        if emit_alias {
            out.push(type_alias_stmt(
                &class.name,
                root_type.clone(),
                &type_params,
                class.pos,
            ));
        }
        out.push(fields_record_stmt(
            &receiver.name,
            record_fields,
            &type_params,
            &class.type_params,
            class.pos,
            Some(index),
        ));
        if let Some(cells) = &cells {
            out.extend(self.lower_mutable_class(&cells.class));
        }
        let previous_owner = std::mem::replace(
            &mut self.current_mutable,
            cells.as_ref().map(super::cells::Cells::owner),
        );
        let previous = self.vtable_receiver_type.replace(class_type);
        let scope = self.type_scope.len();
        self.type_scope.extend(
            index
                .instantiated_ancestors(&class.name)
                .into_iter()
                .filter(|(ancestor, _)| ancestor.name != class.name)
                .flat_map(|(ancestor, _)| ancestor.type_params.iter().cloned()),
        );
        self.emit_subclass_methods(class, &receiver, &type_params, &fields, &methods, out);
        self.type_scope.truncate(scope);
        self.vtable_receiver_type = previous;
        self.current_mutable = previous_owner;
        if let Some(vbase) = index.vtable_bases.get(root) {
            let signatures: Vec<_> = vbase
                .methods
                .iter()
                .cloned()
                .map(|method| super::generic_hierarchy::specialize_method(method, base, &instance))
                .collect();
            if index.family_slots(root).iter().any(|s| s.is_callable()) {
                self.raises_null_check = true;
            }
            let family = FamilyRecord {
                root: root_type,
                slots: index.slot_assignments(&class.name, root),
            };
            let (from_fields, ctor) = vtable_ctor_fns(
                class,
                family,
                &receiver,
                &fields,
                cells.as_ref(),
                vbase,
                &signatures,
                &methods,
                Some(index),
            );
            out.push(from_fields);
            out.push(ctor);
        }
    }

    fn lower_widget_subclass(
        &mut self,
        class: &DartClass,
        kind: WidgetKind,
        index: &ProjectIndex,
    ) -> Vec<Stmt> {
        let fields = index.inherited_fields(&class.name);
        let methods: Vec<DartFn> = index
            .inherited_methods(&class.name)
            .into_iter()
            .filter(|m| kind != WidgetKind::Stateful || m.name != "createState")
            .collect();
        let receiver = TypeExpr::named(format!("{}_Fields", class.name));
        let mut out = vec![
            type_alias_stmt(&class.name, TypeExpr::named("Widget"), &[], class.pos),
            fields_record_stmt(
                &receiver.name,
                &fields,
                &[],
                &class.type_params,
                class.pos,
                Some(index),
            ),
        ];
        self.emit_subclass_methods(class, &receiver, &[], &fields, &methods, &mut out);
        let ctor = match kind {
            WidgetKind::Stateless => stateless_ctor_fn(
                class,
                &receiver,
                &fields,
                index.stateless_fields.as_deref(),
            ),
            WidgetKind::Stateful => {
                let companion = self.find_companion_state(class, index);
                if companion.is_none() {
                    self.raises_null_check = true;
                }
                stateful_ctor_fn(
                    class,
                    &receiver,
                    &fields,
                    index.stateless_fields.as_deref(),
                    companion.as_ref(),
                )
            }
            WidgetKind::Inherited => inherited_ctor_fn(class, &receiver, &fields),
        };
        out.push(ctor);
        self.lower_class_static_members(class, &mut out);
        out
    }

    fn find_companion_state(
        &self,
        class: &DartClass,
        index: &ProjectIndex,
    ) -> Option<CompanionState> {
        let (own_file, _) = index.classes.get(&class.name)?;
        let (_, state_cls) = index.classes.values().find(|(file_idx, candidate)| {
            file_idx == own_file
                && super::state::state_base(candidate)
                    .and_then(|base| base.widget_type().map(str::to_owned))
                    .as_deref()
                    == Some(class.name.as_str())
        })?;
        let has_build = state_cls
            .methods
            .iter()
            .any(|m| !m.is_static && m.name == "build" && m.body.is_some());
        if !has_build {
            return None;
        }
        let has_init = state_cls
            .methods
            .iter()
            .any(|m| !m.is_static && m.name == "initState" && m.body.is_some());
        let qualify = |name: &str| {
            if self.multi_state_file {
                format!("{}_{name}", state_cls.name)
            } else {
                name.to_owned()
            }
        };
        Some(CompanionState {
            runner: format!("{}_run", state_cls.name),
            fresh_fn: super::state_cells::fresh_name(&state_cls.name),
            build_fn: qualify("build"),
            init_fn: has_init.then(|| qualify("initState")),
        })
    }

    fn emit_subclass_methods(
        &mut self,
        class: &DartClass,
        receiver: &TypeExpr,
        class_params: &[TypeParam],
        fields: &[DartField],
        methods: &[DartFn],
        out: &mut Vec<Stmt>,
    ) {
        let field_names: BTreeSet<String> = fields.iter().map(|f| f.name.clone()).collect();
        let old_types = self.install_field_types(fields);
        let prev = std::mem::replace(&mut self.current_fields, field_names);
        let dispatch = super::super_calls::SelfDispatch::new(&class.name, methods);
        let previous_dispatch = self.self_dispatch.replace(dispatch);
        let index = self.project;
        for method in methods {
            let owner = index
                .and_then(|p| p.method_definer(&class.name, &method.name))
                .unwrap_or_else(|| class.name.clone());
            let name = format!("{}_{}", class.name, method.name);
            if method.body.is_none()
                && method.is_getter
                && fields.iter().any(|f| !f.is_static && f.name == method.name)
            {
                out.push(Stmt::Function {
                    name,
                    type_params: class_params.to_vec(),
                    parameters: vec![Parameter {
                        name: "this".to_owned(),
                        ty: Some(receiver.clone()),
                        inline_constraint: false,
                    }],
                    return_type: method.return_type.as_ref().map(dart_lower_type),
                    effects: Vec::new(),
                    effect_tail: None,
                    effect_row_present: false,
                    body: Expr::FieldAccess {
                        target: Box::new(Expr::Identifier("this".to_owned())),
                        field: method.name.clone(),
                    },
                    doc: None,
                    position: Some(method.pos),
                });
                continue;
            }
            self.emit_method_copy(method, &owner, name, receiver, class_params, out);
        }
        let mut emitted = BTreeSet::new();
        loop {
            let pending = self.take_super_needs(&emitted);
            if pending.is_empty() {
                break;
            }
            for (definer, method_name) in pending {
                let found = index.and_then(|p| p.method_in(&class.name, &definer, &method_name));
                if let Some(method) = found {
                    let name =
                        super::super_calls::super_fn_name(&class.name, &definer, &method_name);
                    self.emit_method_copy(&method, &definer, name, receiver, class_params, out);
                }
                let _ = emitted.insert((definer, method_name));
            }
        }
        self.self_dispatch = previous_dispatch;
        self.current_fields = prev;
        self.field_types = old_types;
    }

    /// `method`, written in `owner`, lowered against `receiver` as `name`.
    fn emit_method_copy(
        &mut self,
        method: &DartFn,
        owner: &str,
        name: String,
        receiver: &TypeExpr,
        class_params: &[TypeParam],
        out: &mut Vec<Stmt>,
    ) {
        let lowered = self.with_method_owner(owner, |this| {
            this.lower_function(method, Some(&receiver.name))
        });
        let Some(mut stmt) = lowered else {
            return;
        };
        let reads_receiver = super::super_calls::reads_this(&stmt);
        if let Stmt::Function {
            name: fn_name,
            parameters,
            type_params,
            ..
        } = &mut stmt
        {
            *fn_name = name;
            if let Some(first) = parameters.first_mut() {
                first.ty = Some(receiver.clone());
                if !reads_receiver {
                    // A body that never reads its receiver binds it unnamed.
                    "_this".clone_into(&mut first.name);
                }
            }
            drop(type_params.splice(0..0, class_params.iter().cloned()));
        }
        out.push(stmt);
    }

    fn lower_class_static_members(&mut self, class: &DartClass, out: &mut Vec<Stmt>) {
        for field in class.fields.iter().filter(|f| f.is_static) {
            self.lower_static_field(&class.name, field, out);
        }
        for method in class.methods.iter().filter(|m| m.is_static) {
            if let Some(mut stmt) = self.lower_function(method, None) {
                if let Stmt::Function { name, .. } = &mut stmt {
                    *name = format!("{}_{name}", class.name);
                }
                out.push(stmt);
            }
        }
    }
}

fn type_alias_stmt(name: &str, target: TypeExpr, type_params: &[TypeParam], pos: Position) -> Stmt {
    Stmt::Type {
        name: name.to_owned(),
        type_params: type_params.to_vec(),
        variants: Vec::new(),
        alias: Some(target),
        validation_func: None,
        opaque: false,
        doc: None,
        position: Some(pos),
    }
}

fn fields_record_stmt(
    fields_name: &str,
    fields: &[DartField],
    type_params: &[TypeParam],
    dart_type_params: &[String],
    pos: Position,
    project: Option<&ProjectIndex>,
) -> Stmt {
    Stmt::Type {
        name: fields_name.to_owned(),
        type_params: type_params.to_vec(),
        variants: vec![TypeVariant {
            name: fields_name.to_owned(),
            fields: fields_to_type_fields(fields, dart_type_params, project),
        }],
        alias: None,
        validation_func: None,
        opaque: false,
        doc: None,
        position: Some(pos),
    }
}

fn fields_to_type_fields(
    fields: &[DartField],
    _type_params: &[String],
    project: Option<&ProjectIndex>,
) -> Vec<TypeField> {
    fields
        .iter()
        .map(|f| TypeField {
            name: f.name.clone(),
            ty: f.ty.as_ref().map_or_else(
                || "any".to_owned(),
                |t| {
                    let padded = project.map_or_else(|| t.clone(), |p| p.pad_raw_generics(t));
                    dart_type_string(&padded)
                },
            ),
            constraint: None,
            effects: None,
        })
        .collect()
}

pub(super) fn method_fn_type_string(method: &DartFn) -> String {
    let params: Vec<String> = method
        .params
        .iter()
        .map(|p| {
            p.ty.as_ref()
                .map_or_else(|| "any".to_owned(), dart_type_string)
        })
        .collect();
    let ret = method
        .return_type
        .as_ref()
        .map_or_else(|| "Unit".to_owned(), dart_type_string);
    format!("fn({}) -> {ret}", params.join(", "))
}

/// The family record a vtable constructor builds, and the member slot values
/// it fills ([FLAVOR-DART-MEMBER-SLOTS]).
struct FamilyRecord {
    root: TypeExpr,
    slots: Vec<FieldAssignment>,
}

#[expect(clippy::too_many_arguments)]
fn vtable_ctor_fns(
    class: &DartClass,
    FamilyRecord { root, slots }: FamilyRecord,
    receiver: &TypeExpr,
    fields: &[DartField],
    cells: Option<&super::cells::Cells>,
    vbase: &VtableBase,
    methods: &[DartFn],
    impl_methods: &[DartFn],
    project: Option<&ProjectIndex>,
) -> (Stmt, Stmt) {
    let mut ctor_fields: Vec<FieldAssignment> = vbase
        .fields
        .iter()
        .map(|f| FieldAssignment {
            name: f.name.clone(),
            value: Expr::FieldAccess {
                target: Box::new(Expr::Identifier("__self".to_owned())),
                field: f.name.clone(),
            },
        })
        .collect();
    if vbase.nominal_runtime_type {
        ctor_fields.push(super::lower_runtime_type::runtime_type_assignment(
            &class.name,
        ));
    }
    ctor_fields.extend(slots);
    for method in methods {
        let impl_method = impl_methods.iter().find(|m| m.name == method.name);
        ctor_fields.push(FieldAssignment {
            name: method.name.clone(),
            value: method_closure_expr(&class.name, method, impl_method),
        });
    }
    let from_fields_name = format!("{}_from_fields", class.name);
    let tparams = lower_type_params(&class.type_params);
    let from_fields_fn = Stmt::Function {
        name: from_fields_name.clone(),
        type_params: tparams.clone(),
        parameters: vec![Parameter {
            name: "__self".to_owned(),
            ty: Some(receiver.clone()),
            inline_constraint: false,
        }],
        return_type: Some(root.clone()),
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body: Expr::TypeConstructor {
            name: root.name.clone(),
            type_args: root.generic_params.clone(),
            fields: ctor_fields,
        },
        doc: None,
        position: Some(class.pos),
    };
    let mut record: Vec<FieldAssignment> = cells
        .map_or(fields, |cells| cells.record_fields.as_slice())
        .iter()
        .filter(|f| f.name != super::cells::CELLS_FIELD)
        .map(field_from_param)
        .collect();
    record.extend(cells.map(super::cells::Cells::handle_assignment));
    let body = build_self_then_return(
        receiver,
        record,
        Expr::Call {
            function: Box::new(Expr::Identifier(from_fields_name)),
            arguments: vec![Expr::Identifier("__self".to_owned())],
            named_arguments: Vec::new(),
        },
        class.pos,
    );
    let ctor_fn = ctor_fn_stmt(&class.name, fields, root, body, tparams, class.pos, project);
    (from_fields_fn, ctor_fn)
}

struct CompanionState {
    runner: String,
    fresh_fn: String,
    build_fn: String,
    init_fn: Option<String>,
}

fn stateless_wrapper(
    class: &DartClass,
    receiver: &TypeExpr,
    fields: &[DartField],
    stateless_fields: Option<&[String]>,
    build_body: Expr,
) -> Stmt {
    let build_closure = Expr::Lambda {
        parameters: vec![Parameter {
            name: "context".to_owned(),
            ty: Some(TypeExpr::named("BuildContext")),
            inline_constraint: false,
        }],
        return_type: Some(TypeExpr::named("Widget")),
        body: Box::new(build_body),
        position: Some(class.pos),
    };
    let mut assigns = Vec::new();
    let expected = stateless_fields.unwrap_or(&[]);
    if expected.is_empty() || expected.iter().any(|n| n == "typeName") {
        assigns.push(FieldAssignment {
            name: "typeName".to_owned(),
            value: Expr::Str(class.name.clone()),
        });
    }
    assigns.push(FieldAssignment {
        name: "build".to_owned(),
        value: build_closure,
    });
    let value = Expr::TypeConstructor {
        name: "Stateless".to_owned(),
        type_args: Vec::new(),
        fields: assigns,
    };
    let record = fields.iter().map(field_from_param).collect();
    let body = build_self_then_return(receiver, record, value, class.pos);
    ctor_fn_stmt(
        &class.name,
        fields,
        TypeExpr::named("Widget"),
        body,
        Vec::new(),
        class.pos,
        None,
    )
}

fn stateless_ctor_fn(
    class: &DartClass,
    receiver: &TypeExpr,
    fields: &[DartField],
    stateless_fields: Option<&[String]>,
) -> Stmt {
    let build_body = Expr::Call {
        function: Box::new(Expr::Identifier(format!("{}_build", class.name))),
        arguments: vec![
            Expr::Identifier("__self".to_owned()),
            Expr::Identifier("context".to_owned()),
        ],
        named_arguments: Vec::new(),
    };
    stateless_wrapper(class, receiver, fields, stateless_fields, build_body)
}

fn stateful_ctor_fn(
    class: &DartClass,
    receiver: &TypeExpr,
    fields: &[DartField],
    stateless_fields: Option<&[String]>,
    companion: Option<&CompanionState>,
) -> Stmt {
    let build_body = if let Some(state) = companion {
        let build_call = Expr::Call {
            function: Box::new(Expr::Identifier(state.build_fn.clone())),
            arguments: vec![Expr::Identifier("context".to_owned())],
            named_arguments: Vec::new(),
        };
        let work_body = if let Some(init_fn) = &state.init_fn {
            let call = |name: &str| Expr::Call {
                function: Box::new(Expr::Identifier(name.to_owned())),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            };
            let once = |answer: bool, body: Expr| osprey_ast::MatchArm {
                pattern: osprey_ast::Pattern::Literal(Box::new(Expr::Bool(answer))),
                body,
            };
            // Flutter calls `initState` once, when the `State` is created.
            Expr::Block {
                statements: vec![Stmt::Expr {
                    value: Expr::Match {
                        value: Box::new(call(&state.fresh_fn)),
                        arms: vec![
                            once(true, call(init_fn)),
                            once(false, super::lower_expr::unit_expr()),
                        ],
                    },
                    doc: None,
                    position: Some(class.pos),
                }],
                value: Some(Box::new(build_call)),
                position: Some(class.pos),
            }
        } else {
            build_call
        };
        Expr::Call {
            function: Box::new(Expr::Identifier(state.runner.clone())),
            arguments: vec![
                Expr::Identifier("__self".to_owned()),
                Expr::Lambda {
                    parameters: Vec::new(),
                    return_type: Some(TypeExpr::named("Widget")),
                    body: Box::new(work_body),
                    position: Some(class.pos),
                },
            ],
            named_arguments: Vec::new(),
        }
    } else {
        Expr::Call {
            function: Box::new(Expr::Path(osprey_ast::SymbolPath::new(
                super::nullable::UNFILLED_PATH,
            ))),
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        }
    };
    stateless_wrapper(class, receiver, fields, stateless_fields, build_body)
}

fn inherited_ctor_fn(class: &DartClass, receiver: &TypeExpr, fields: &[DartField]) -> Stmt {
    let value = Expr::TypeConstructor {
        name: "InheritedScope".to_owned(),
        type_args: Vec::new(),
        fields: vec![
            FieldAssignment {
                name: "typeName".to_owned(),
                value: Expr::Str(class.name.clone()),
            },
            FieldAssignment {
                name: "data".to_owned(),
                value: super::imperative::returned(Expr::Identifier("__self".to_owned())),
            },
            FieldAssignment {
                name: "child".to_owned(),
                value: Expr::FieldAccess {
                    target: Box::new(Expr::Identifier("__self".to_owned())),
                    field: "child".to_owned(),
                },
            },
        ],
    };
    let record = fields.iter().map(field_from_param).collect();
    let body = build_self_then_return(receiver, record, value, class.pos);
    ctor_fn_stmt(
        &class.name,
        fields,
        TypeExpr::named("Widget"),
        body,
        Vec::new(),
        class.pos,
        None,
    )
}

pub(super) fn method_closure_expr(
    class_name: &str,
    method: &DartFn,
    impl_method: Option<&DartFn>,
) -> Expr {
    let parameters: Vec<Parameter> = method
        .params
        .iter()
        .map(|p| Parameter {
            name: p.name.clone(),
            ty: p.ty.as_ref().map(dart_lower_type),
            inline_constraint: false,
        })
        .collect();
    let mut arguments = vec![Expr::Identifier("__self".to_owned())];
    for (idx, p) in method.params.iter().enumerate() {
        let mut arg = Expr::Identifier(p.name.clone());
        let base_nullable = matches!(p.ty.as_ref(), Some(DartType::Nullable(_)));
        let impl_param_ty = impl_method
            .and_then(|m| m.params.get(idx))
            .and_then(|ip| ip.ty.as_ref());
        let impl_nullable = matches!(impl_param_ty, Some(DartType::Nullable(_)));
        if impl_nullable && !base_nullable {
            let impl_inner_erased = matches!(
                impl_param_ty,
                Some(DartType::Nullable(inner))
                    if matches!(inner.as_ref(), DartType::Named { name, args, .. }
                        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic"))
            );
            if impl_inner_erased {
                let up = format!("__dart#up{idx}");
                arg = Expr::Block {
                    statements: vec![Stmt::Let {
                        name: up.clone(),
                        mutable: false,
                        ty: Some(TypeExpr::named("any")),
                        value: arg,
                        doc: None,
                        position: Some(method.pos),
                    }],
                    value: Some(Box::new(super::imperative::returned(Expr::Identifier(up)))),
                    position: Some(method.pos),
                };
            } else {
                arg = super::imperative::returned(arg);
            }
        }
        arguments.push(arg);
    }
    let mut call = Expr::Call {
        function: Box::new(Expr::Identifier(format!("{class_name}_{}", method.name))),
        arguments,
        named_arguments: Vec::new(),
    };
    let base_ret_nullable = matches!(
        method.return_type.as_ref().map(super::lower::awaited),
        Some(DartType::Nullable(_))
    );
    let impl_ret_nullable = impl_method
        .and_then(|m| m.return_type.as_ref())
        .is_some_and(|t| matches!(super::lower::awaited(t), DartType::Nullable(_)));
    if base_ret_nullable && !impl_ret_nullable {
        call = super::imperative::returned(call);
    }
    Expr::Lambda {
        parameters,
        return_type: method.return_type.as_ref().map(dart_lower_type),
        body: Box::new(call),
        position: Some(method.pos),
    }
}

/// A record field set from the constructor parameter of the same name.
fn field_from_param(field: &DartField) -> FieldAssignment {
    FieldAssignment {
        name: field.name.clone(),
        value: Expr::Identifier(field.name.clone()),
    }
}

fn build_self_then_return(
    receiver: &TypeExpr,
    assigns: Vec<FieldAssignment>,
    result: Expr,
    pos: Position,
) -> Expr {
    let self_let = Stmt::Let {
        name: "__self".to_owned(),
        mutable: false,
        ty: None,
        value: Expr::TypeConstructor {
            name: receiver.name.clone(),
            type_args: receiver.generic_params.clone(),
            fields: assigns,
        },
        doc: None,
        position: Some(pos),
    };
    Expr::Block {
        statements: vec![self_let],
        value: Some(Box::new(result)),
        position: Some(pos),
    }
}

fn ctor_fn_stmt(
    class_name: &str,
    fields: &[DartField],
    ret_type: TypeExpr,
    body: Expr,
    type_params: Vec<TypeParam>,
    pos: Position,
    project: Option<&ProjectIndex>,
) -> Stmt {
    let parameters: Vec<Parameter> = fields
        .iter()
        .map(|f| Parameter {
            name: f.name.clone(),
            ty: f.ty.as_ref().map(|t| {
                let padded = project.map_or_else(|| t.clone(), |p| p.pad_raw_generics(t));
                dart_lower_type(&padded)
            }),
            inline_constraint: false,
        })
        .collect();
    Stmt::Function {
        name: format!("{class_name}_new"),
        type_params,
        parameters,
        return_type: Some(ret_type),
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body,
        doc: None,
        position: Some(pos),
    }
}
