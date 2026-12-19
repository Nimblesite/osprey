//! [FLAVOR-DART-METHODS] Instance members of a plain class (one lowered as a
//! record, outside every vtable family) belong to that class: each becomes the
//! function `Class_member` taking `this: Class`, exactly as a vtable
//! subclass's copies do. Two classes in one library, or in two imported
//! libraries, may then declare the same member. A call `x.m(…)`, a getter
//! read `x.g` and `==` reach the function of the class that declares `m` in
//! `x`'s declared class chain; inside the class, `m(…)`, `this.m(…)` and a
//! bare getter `g` reach its own member through the shared self dispatch.
use super::ast::{DartClass, DartExpr, DartFn, DartType};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use super::super_calls::SelfDispatch;
use osprey_ast::{Expr, Stmt};

/// The function a plain class's instance member lowers to.
pub(super) fn member_fn_name(class: &str, member: &str) -> String {
    format!("{class}_{member}")
}

impl ProjectIndex {
    /// Whether `class`'s instance members are `Class_member` functions: a
    /// plain record or a mutable store, not a `State` or widget, not part of a
    /// vtable family, a sealed hierarchy or a static namespace.
    pub(super) fn scopes_members(&self, class: &str) -> bool {
        let Some((_, declared)) = self.classes.get(class) else {
            return false;
        };
        is_plain(declared)
            && !self.shared_class_names.contains(class)
            && self.vtable_family(class).is_none()
            && !self.sealed_parents.contains_key(class)
            && !self.sealed_parents.values().any(|parent| parent == class)
    }

    /// The function `class`'s instance `member` lowers to, when the class in
    /// its chain that declares it is plain.
    pub(super) fn scoped_member(&self, class: &str, member: &str) -> Option<String> {
        let declarer = self.member_declarer(class, member)?;
        self.scopes_members(&declarer)
            .then(|| member_fn_name(&declarer, member))
    }

    /// The function `member` lowers to through a receiver whose class is not
    /// known statically, when exactly one plain class declares it.
    pub(super) fn sole_scoped_member(&self, member: &str) -> Option<String> {
        if is_stdlib_member(member)
            || self.classes.values().any(|(_, class)| {
                class
                    .fields
                    .iter()
                    .any(|field| !field.is_static && field.name == member)
            })
        {
            return None;
        }
        let mut declarers = self.classes.values().filter(|(_, class)| {
            class
                .methods
                .iter()
                .any(|method| method.name == member && !method.is_static)
        });
        let (_, only) = declarers.next()?;
        (declarers.next().is_none() && self.scopes_members(&only.name))
            .then(|| member_fn_name(&only.name, member))
    }
}

fn is_stdlib_member(member: &str) -> bool {
    matches!(
        member,
        "isEmpty"
            | "isNotEmpty"
            | "length"
            | "first"
            | "last"
            | "single"
            | "reversed"
            | "indexed"
            | "add"
            | "addAll"
            | "clear"
            | "contains"
            | "containsKey"
            | "containsValue"
            | "map"
            | "where"
            | "expand"
            | "fold"
            | "reduce"
            | "any"
            | "every"
            | "forEach"
            | "toList"
            | "toSet"
            | "toString"
            | "hashCode"
            | "indexOf"
            | "sublist"
            | "join"
            | "split"
            | "trim"
            | "startsWith"
            | "endsWith"
            | "replaceAll"
            | "remove"
            | "removeAt"
            | "insert"
            | "sort"
            | "keys"
            | "values"
            | "entries"
            | "putIfAbsent"
            | "update"
            | "cast"
            | "skip"
            | "take"
            | "firstWhere"
            | "lastWhere"
            | "singleWhere"
            | "value"
    )
}

/// `T` for `T?`.
fn non_nullable(ty: DartType) -> DartType {
    match ty {
        DartType::Nullable(inner) => *inner,
        other => other,
    }
}

/// A class `lower_class` lowers as a record (or standalone abstract/mixin type)
/// with free member functions.
fn is_plain(class: &DartClass) -> bool {
    !class.is_sealed
        && super::state::state_base(class).is_none()
        && !super::lower::is_static_only_class(class)
}

impl Lowerer<'_> {
    /// The method name `target.member` calls: its plain declaring class's
    /// function when `target`'s declared class is known, else `member`.
    pub(super) fn receiver_member(&mut self, target: &DartExpr, member: &str) -> String {
        let (scoped, declarer) = self.resolve_receiver_member(target, member);
        if let Some(declarer) = declarer {
            // Dart calls a method on any value it holds, imported or not:
            // the declaring library's function is imported for it (#734).
            self.record_member_import(&declarer, &scoped);
        }
        scoped
    }

    /// The function `target.member` lowers to, and the class declaring it
    /// when that is known statically.
    fn resolve_receiver_member(&self, target: &DartExpr, member: &str) -> (String, Option<String>) {
        if matches!(target, DartExpr::Ident(name) if name == "this")
            && let Some(dispatch) = self.self_dispatch.as_ref().filter(|d| d.is_plain())
            && let Some(scoped) = self
                .project
                .and_then(|project| project.scoped_member(dispatch.class(), member))
        {
            return (scoped, None);
        }
        let Some(project) = self.project else {
            return (member.to_owned(), None);
        };
        let owner = match self.expression_type_hint(target).map(non_nullable) {
            Some(DartType::Named { name, .. }) => Some(name),
            _ => None,
        };
        let declared = owner.as_deref().and_then(|owner| {
            let scoped = project.scoped_member(owner, member)?;
            Some((scoped, project.member_declarer(owner, member)))
        });
        if let Some(declared) = declared {
            return declared;
        }
        let scoped = match owner.as_deref() {
            Some(owner) => project
                .enum_methods
                .get(owner)
                .is_some_and(|methods| methods.contains(member))
                .then(|| (member_fn_name(owner, member), Some(owner.to_owned()))),
            None => project
                .sole_scoped_member(member)
                .map(|scoped| (scoped, None)),
        };
        scoped.unwrap_or_else(|| {
            let extension = project.extension_member(owner.as_deref(), member);
            (extension.unwrap_or_else(|| member.to_owned()), None)
        })
    }

    /// Lower a plain class's members with its own instance methods dispatched
    /// directly ([`SelfDispatch`]).
    pub(super) fn with_plain_dispatch<T>(
        &mut self,
        class: &DartClass,
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let scoped = self
            .project
            .is_some_and(|project| project.scopes_members(&class.name));
        if !scoped {
            return lower(self);
        }
        let methods: Vec<_> = class
            .methods
            .iter()
            .filter(|method| !method.is_static)
            .cloned()
            .collect();
        let dispatch = SelfDispatch::plain(&class.name, &methods);
        let previous = self.self_dispatch.replace(dispatch);
        let value = lower(self);
        self.self_dispatch = previous;
        value
    }

    /// Lower one instance method of `class`, named `Class_member` when the
    /// class scopes its members, with its own members dispatched directly.
    pub(super) fn lower_instance_method(
        &mut self,
        class: &DartClass,
        method: &DartFn,
    ) -> Option<Stmt> {
        let mut stmt =
            self.with_plain_dispatch(class, |this| this.lower_function(method, Some(&class.name)))?;
        if let Stmt::Function { name, .. } = &mut stmt
            && let Some(scoped) = super::operators::scoped_index_operator(&class.name, name)
                .or_else(|| self.plain_member_name(&class.name, name))
        {
            *name = scoped;
        }
        Some(stmt)
    }

    /// The function an instance member `name` of plain class `class` lowers to.
    pub(super) fn plain_member_name(&self, class: &str, name: &str) -> Option<String> {
        self.project
            .is_some_and(|project| project.scopes_members(class))
            .then(|| member_fn_name(class, name))
    }

    /// A bare getter `g` inside a plain class's member: `Class_g(this)`.
    pub(super) fn plain_getter_read(&self, name: &str) -> Option<Expr> {
        let dispatch = self.self_dispatch.as_ref()?;
        if !dispatch.is_plain() || !dispatch.has_getter(name) {
            return None;
        }
        Some(Expr::Call {
            function: Box::new(Expr::Identifier(member_fn_name(dispatch.class(), name))),
            arguments: vec![Expr::Identifier("this".to_owned())],
            named_arguments: Vec::new(),
        })
    }
}
