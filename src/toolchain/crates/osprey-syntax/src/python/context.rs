//! Source identities and lexical scope owned exclusively by the Python frontend.
use super::keywords::Callee;
use crate::{BindingKind, BindingRange, SyntaxError};
use osprey_ast::{Expr, Parameter, Position, Stmt, TypeExpr};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(super) type Result<T> = std::result::Result<T, SyntaxError>;

pub(super) struct Lowerer<'s> {
    pub(super) source: &'s str,
    scopes: Vec<Scope>,
    owners: Vec<Position>,
    generated: usize,
    pub(super) errors: Vec<SyntaxError>,
    pub(super) bindings: Vec<BindingRange>,
    pub(super) annotations: Vec<crate::AnnotationEdit>,
    pub(super) exports: BTreeMap<String, Position>,
    /// The first `callable(x)` of the file, if it has one.
    pub(super) callable_question: Option<Position>,
}

#[derive(Default)]
struct Scope {
    bindings: BTreeMap<String, bool>,
    mutable: BTreeSet<String>,
    /// Every name an assignment in this scope's body writes, nested blocks included.
    assigned: BTreeSet<String>,
    typing_names: BTreeMap<String, String>,
    constructors: BTreeSet<String>,
    imports: BTreeSet<String>,
    callees: BTreeMap<String, Callee>,
    function_boundary: bool,
}

impl Scope {
    fn new(function_boundary: bool) -> Self {
        Self {
            function_boundary,
            ..Self::default()
        }
    }
}

pub(super) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

pub(super) fn position(node: Node<'_>) -> Position {
    crate::default::position_from_point(node.start_position())
}

/// Build the unannotated callback used by iterator-based lowering.
pub(super) fn callback(names: &[&str], body: Expr, node: Node<'_>) -> Expr {
    Expr::Lambda {
        parameters: names
            .iter()
            .map(|name| Parameter {
                name: (*name).to_owned(),
                ty: None,
                inline_constraint: false,
            })
            .collect(),
        return_type: None,
        body: Box::new(body),
        position: Some(position(node)),
    }
}

pub(super) fn unit() -> Expr {
    Expr::Block {
        statements: Vec::new(),
        value: None,
        position: None,
    }
}

impl<'s> Lowerer<'s> {
    pub(super) fn new(source: &'s str) -> Self {
        Self {
            source,
            scopes: vec![Scope::new(true)],
            owners: Vec::new(),
            generated: 0,
            errors: Vec::new(),
            bindings: Vec::new(),
            annotations: Vec::new(),
            exports: BTreeMap::new(),
            callable_question: None,
        }
    }

    pub(super) fn text(&self, node: Node<'_>) -> &'s str {
        self.source.get(node.byte_range()).unwrap_or_default()
    }

    pub(super) fn error(node: Node<'_>, message: impl Into<String>) -> SyntaxError {
        SyntaxError {
            message: message.into(),
            position: position(node),
        }
    }

    pub(super) fn field<'t>(node: Node<'t>, name: &str) -> Result<Node<'t>> {
        node.child_by_field_name(name)
            .ok_or_else(|| Self::error(node, crate::missing_node(name)))
    }

    pub(super) fn single<'t>(&self, node: Node<'t>) -> Result<Node<'t>> {
        let items = children(node);
        match items.as_slice() {
            [item] => Ok(*item),
            _ => self.unsupported(node),
        }
    }

    pub(super) fn unsupported<T>(&self, node: Node<'_>) -> Result<T> {
        Err(Self::error(
            node,
            crate::unsupported("Python", &format!("`{}`", self.text(node))),
        ))
    }

    pub(super) fn scoped<T>(
        &mut self,
        boundary: bool,
        action: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.scopes.push(Scope::new(boundary));
        let result = action(self);
        drop(self.scopes.pop());
        result
    }

    /// A fresh compiler-generated binding name, unspellable in source.
    pub(super) fn fresh(&mut self, role: &str) -> String {
        let name = osprey_ast::generated_name(role, self.generated);
        self.generated += 1;
        name
    }

    pub(super) fn lookup(&self, name: &str) -> Option<bool> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.bindings.get(name).copied())
    }

    pub(super) fn file_scope(&self) -> bool {
        self.scopes.len() == 1
    }

    pub(super) fn import_binding(&mut self, node: Node<'_>) -> Result<()> {
        self.bind(node, false)?;
        let name = self.text(node).to_owned();
        self.in_current_scope(|scope| {
            let _ = scope.imports.insert(name);
        });
        Ok(())
    }

    pub(super) fn imported_name(&self, name: &str) -> bool {
        self.scope_of(name)
            .is_some_and(|scope| scope.imports.contains(name))
    }

    pub(super) fn typing_name(&self, name: &str) -> Option<&str> {
        self.scope_of(name)?
            .typing_names
            .get(name)
            .map(String::as_str)
    }

    pub(super) fn import_typing_name(&mut self, name: String, canonical: String) {
        self.in_current_scope(|scope| {
            drop(scope.typing_names.insert(name, canonical));
        });
    }

    pub(super) fn record_constructor(&mut self, name: Node<'_>) {
        let name = self.text(name).to_owned();
        self.in_current_scope(|scope| {
            let _ = scope.constructors.insert(name);
        });
    }

    /// The innermost scope that binds `name`, if any does.
    fn scope_of(&self, name: &str) -> Option<&Scope> {
        self.scopes
            .iter()
            .rev()
            .find(|scope| scope.bindings.contains_key(name))
    }

    /// Run `record` against the innermost open scope, when the lowerer has one.
    fn in_current_scope(&mut self, record: impl FnOnce(&mut Scope)) {
        if let Some(scope) = self.scopes.last_mut() {
            record(scope);
        }
    }

    pub(super) fn is_constructor(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .rev()
            .find(|scope| scope.bindings.contains_key(name))
            .map_or_else(
                || osprey_ast::is_constructor_name(name),
                |scope| scope.constructors.contains(name),
            )
    }

    pub(super) fn assignment_kind(&self, name: &str) -> Option<bool> {
        for scope in self.scopes.iter().rev() {
            if let Some(mutable) = scope.bindings.get(name) {
                return Some(*mutable);
            }
            if scope.function_boundary {
                break;
            }
        }
        None
    }

    pub(super) fn will_be_assigned(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.mutable.contains(name))
    }

    pub(super) fn plan_bindings(&mut self, node: Node<'_>) {
        let mut counts = BTreeMap::new();
        for child in children(node) {
            self.count_writes(child, &mut counts);
        }
        let callees = self.callees(node, &counts);
        if let Some(scope) = self.scopes.last_mut() {
            scope.callees.extend(callees);
            scope.assigned.extend(counts.keys().cloned());
            scope.mutable.extend(
                counts
                    .into_iter()
                    .filter_map(|(name, count)| (count > 1).then_some(name)),
            );
        }
    }

    /// What `name` stands for when it is called here. A name that no scope of
    /// the file binds is a builtin's.
    pub(super) fn callee_named(&self, name: &str) -> Callee {
        self.callee_bound_to(name).unwrap_or(Callee::Declared(None))
    }

    /// What the file binds `name` to. What a function binds is a value.
    pub(super) fn callee_bound_to(&self, name: &str) -> Option<Callee> {
        let mut scopes = self.scopes.iter().enumerate().rev();
        scopes.find_map(|(depth, scope)| {
            let bound = || {
                let value = depth > 0 && !scope.imports.contains(name);
                let callee = if value {
                    Callee::Value
                } else {
                    Callee::Declared
                };
                scope.bindings.contains_key(name).then(|| callee(None))
            };
            scope.callees.get(name).cloned().or_else(bound)
        })
    }

    /// A read of `name` the function it is in assigns but has not bound yet.
    /// Python makes every assigned name local to its whole function, so this
    /// read is an `UnboundLocalError`; lowering it to the outer binding instead
    /// silently left the outer value unchanged (#364).
    pub(super) fn unbound_local(&self, name: &str) -> bool {
        for scope in self.scopes.iter().rev() {
            if scope.bindings.contains_key(name) {
                return false;
            }
            if scope.function_boundary {
                return scope.assigned.contains(name);
            }
        }
        false
    }

    fn count_writes(&self, node: Node<'_>, counts: &mut BTreeMap<String, usize>) {
        if matches!(
            node.kind(),
            "function_definition" | "class_definition" | "lambda"
        ) {
            return;
        }
        if node.kind() == "if_statement" {
            let mut inner = BTreeMap::new();
            for child in children(node) {
                self.count_writes(child, &mut inner);
            }
            self.count_joined_writes(node, &mut inner);
            for (name, count) in inner {
                *counts.entry(name).or_default() += count;
            }
            return;
        }
        if node.kind() == "assignment"
            && let Some(name) = node
                .child_by_field_name("left")
                .filter(|n| n.kind() == "identifier")
        {
            *counts.entry(self.text(name).to_owned()).or_default() += 1;
        }
        for child in children(node) {
            self.count_writes(child, counts);
        }
    }

    /// A name no binding may take: an Osprey intrinsic, or the builtin a
    /// Python spelling lowers onto (`length` for `len`, `intDiv` for `//`).
    fn bindable(node: Node<'_>, name: &str) -> Result<()> {
        if reserved(name) {
            return Err(Self::error(
                node,
                format!("`{name}` is a reserved Osprey intrinsic"),
            ));
        }
        if let Some(python) = python_lowering_target(name) {
            return Err(Self::error(
                node,
                format!("The binding `{name}` hides the builtin that `{python}` becomes in Osprey. Rename it."),
            ));
        }
        Ok(())
    }

    pub(super) fn bind(&mut self, node: Node<'_>, mutable: bool) -> Result<()> {
        let name = self.text(node).to_owned();
        Self::bindable(node, &name)?;
        let Some(scope) = self.scopes.last_mut() else {
            return self.unsupported(node);
        };
        if scope.bindings.insert(name.clone(), mutable).is_some() {
            return Err(Self::error(
                node,
                format!("`{name}` is immutable or declared `Final`, so it cannot be reassigned. Bind a new name instead."),
            ));
        }
        Ok(())
    }

    /// The innermost scope's bindings, so each or-pattern alternative binds
    /// from the same scope ([PATTERN-OR-BINDINGS]).
    pub(super) fn binding_snapshot(&self) -> BTreeMap<String, bool> {
        self.scopes
            .last()
            .map_or_default(|scope| scope.bindings.clone())
    }

    /// Put back bindings taken by [`Self::binding_snapshot`].
    pub(super) fn restore_bindings(&mut self, bindings: BTreeMap<String, bool>) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.bindings = bindings;
        }
    }

    pub(super) fn declaration_name<'t>(&mut self, node: Node<'t>) -> Result<Node<'t>> {
        let name = Self::field(node, "name")?;
        self.bind(name, false)?;
        Ok(name)
    }

    pub(super) fn let_statement(
        &self,
        name: Node<'_>,
        value: Expr,
        mutable: bool,
        ty: Option<TypeExpr>,
    ) -> Stmt {
        Stmt::Let {
            name: self.text(name).into(),
            mutable,
            ty,
            value,
            doc: None,
            position: Some(position(name)),
        }
    }

    pub(super) fn reject_field(&self, node: Node<'_>, name: &str) -> Result<()> {
        if node.child_by_field_name(name).is_some() {
            return self.unsupported(node);
        }
        Ok(())
    }

    pub(super) fn identifier<'t>(&self, node: Node<'t>) -> Result<Node<'t>> {
        self.kind(node, "identifier")
    }

    pub(super) fn kind<'t>(&self, node: Node<'t>, kind: &str) -> Result<Node<'t>> {
        if node.kind() != kind {
            return self.unsupported(node);
        }
        Ok(node)
    }

    pub(super) fn synchronous(node: Node<'_>) -> Result<()> {
        let mut cursor = node.walk();
        if node
            .children(&mut cursor)
            .any(|child| child.kind() == "async")
        {
            return Err(Self::error(
                node,
                "Osprey does not support `async` functions. Use fibers instead.",
            ));
        }
        Ok(())
    }

    pub(super) fn binding(&mut self, node: Node<'_>, owner: Node<'_>, kind: BindingKind) {
        self.push_binding(node, Some(position(owner)), kind);
    }

    pub(super) fn pattern_binding(&mut self, node: Node<'_>) {
        self.push_binding(
            node,
            self.owners.last().copied(),
            BindingKind::PatternBinding,
        );
    }

    fn push_binding(
        &mut self,
        node: Node<'_>,
        owner_position: Option<Position>,
        kind: BindingKind,
    ) {
        self.bindings.push(BindingRange {
            owner_position,
            kind,
            name: self.text(node).to_owned(),
            occurrence: 0,
            range: node.byte_range(),
        });
    }

    pub(super) fn with_owner<T>(
        &mut self,
        owner: Position,
        action: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.owners.push(owner);
        let result = action(self);
        let _ = self.owners.pop();
        result
    }

    pub(super) fn with_top_owner<T>(
        &mut self,
        node: Node<'_>,
        action: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        if self.owners.is_empty() {
            self.with_owner(position(node), action)
        } else {
            action(self)
        }
    }
}

fn reserved(name: &str) -> bool {
    matches!(
        name,
        "perform"
            | "resume"
            | "update"
            | "unwrap_or"
            | "spawn"
            | "await_fiber"
            | "yield_fiber"
            | "send"
            | "recv"
            | "isinstance"
            | "callable"
    )
}

/// The Python spelling whose lowering lands on this Osprey name. Binding the
/// Osprey name would silently redirect that lowering — `len` onto a local
/// `length`, `//` onto a local `intDiv` — so the binding is rejected with a
/// diagnostic naming both names ([FLAVOR-PYTHON-EXPRESSIONS]).
fn python_lowering_target(name: &str) -> Option<&'static str> {
    match name {
        "length" => Some("len"),
        "intDiv" => Some("//"),
        _ => None,
    }
}
