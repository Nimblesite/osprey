//! [FLAVOR-DART-EQUALITY] The `operator ==(Object other)` a class declares. It
//! is only called with an object of its own family, so `other` has that type
//! and `other is C` is decided by the object's class.
use super::ast::{DartClass, DartDecl, DartExpr, DartFn, DartFnBody, DartStmt, DartType};
use super::hierarchy::ProjectIndex;
use super::library_parts::SyntaxFile;
use super::lower::{superclass_name, Lowerer};
use std::collections::BTreeMap;

pub(super) const EQUALITY: &str = "operator ==";

/// The parameter of an `operator ==` that takes any object.
fn any_operand(method: &DartFn) -> Option<&str> {
    let [param] = method.params.as_slice() else {
        return None;
    };
    let any = match &param.ty {
        None => true,
        Some(DartType::Named { name, args, .. }) => name == "Object" && args.is_empty(),
        Some(_) => false,
    };
    let given = method.name == EQUALITY && !method.is_static;
    (given && any && !param.is_named && !param.is_optional).then_some(&param.name)
}

fn is_override(method: &DartFn) -> bool {
    method.name == EQUALITY && !method.is_static && method.body.is_some()
}

/// `method` with its operand typed as `class`.
fn typed(method: &DartFn, class: &str) -> DartFn {
    let mut typed = method.clone();
    if let Some(param) = typed.params.first_mut() {
        param.ty = Some(DartType::Named {
            name: class.to_owned(),
            args: Vec::new(),
            pos: method.pos,
        });
    }
    typed
}

/// Types the operand of each `==` in a family of classes, and leaves out what
/// only saves work: a value that is `other` itself also equals it.
pub(super) fn settle(files: &mut [SyntaxFile]) {
    let mut above = BTreeMap::new();
    for (file, _) in files.iter().flatten() {
        for decl in &file.decls {
            if let DartDecl::Class(class) = decl {
                drop(above.insert(class.name.clone(), Above::of(class)));
            }
        }
    }
    for (file, _) in files.iter_mut().flatten() {
        for decl in &mut file.decls {
            let DartDecl::Class(class) = decl else {
                continue;
            };
            let root = family_root(&class.name, &above);
            for method in &mut class.methods {
                let Some(operand) = any_operand(method).map(str::to_owned) else {
                    continue;
                };
                method.body = method.body.take().map(|body| without(body, &operand));
                if let Some(root) = root {
                    *method = typed(method, root);
                }
            }
        }
    }
}

/// What a class says of the one above it.
struct Above {
    superclass: Option<String>,
    is_open: bool,
    is_generic: bool,
}

impl Above {
    fn of(class: &DartClass) -> Self {
        Self {
            superclass: superclass_name(class),
            is_open: class.is_abstract && !class.is_sealed,
            is_generic: !class.type_params.is_empty(),
        }
    }
}

/// The first class above `class`, or `class` itself, when it is an abstract one
/// whose subclasses all share its type.
fn family_root<'c>(class: &str, all: &'c BTreeMap<String, Above>) -> Option<&'c str> {
    let (mut root, mut at) = all.get_key_value(class)?;
    for _ in 0..all.len() {
        if at.is_generic {
            return None;
        }
        let next = at.superclass.as_ref();
        match next.and_then(|name| all.get_key_value(name)) {
            Some((name, above)) => (root, at) = (name, above),
            None => return at.is_open.then_some(root),
        }
    }
    None
}

fn is_shortcut(expr: &DartExpr, operand: &str) -> bool {
    let DartExpr::Call { callee, args, .. } = expr else {
        return false;
    };
    let is =
        |expr: &DartExpr, wanted: &str| matches!(expr, DartExpr::Ident(name) if name == wanted);
    let [a, b] = args.as_slice() else {
        return false;
    };
    is(callee, "identical")
        && ((is(&a.value, "this") && is(&b.value, operand))
            || (is(&a.value, operand) && is(&b.value, "this")))
}

/// `body` without `if (identical(this, other)) return true;` and
/// `identical(this, other) || `.
fn without(body: DartFnBody, operand: &str) -> DartFnBody {
    let returns_true = |stmts: &[DartStmt]| {
        matches!(stmts, [DartStmt::Return(Some(DartExpr::Bool(true)), _)])
            || matches!(stmts, [DartStmt::Block(inner, _)] if matches!(inner.as_slice(), [DartStmt::Return(Some(DartExpr::Bool(true)), _)]))
    };
    match body {
        DartFnBody::Expr(expr) => DartFnBody::Expr(shortened(expr, operand)),
        DartFnBody::Block(stmts, pos) => {
            let kept = stmts.into_iter().filter(|stmt| {
                !matches!(stmt, DartStmt::If { cond, then_branch, else_branch: None, .. }
                    if is_shortcut(cond, operand) && returns_true(then_branch))
            });
            let kept = kept.map(|stmt| match stmt {
                DartStmt::Return(Some(value), pos) => {
                    DartStmt::Return(Some(shortened(value, operand)), pos)
                }
                other => other,
            });
            DartFnBody::Block(kept.collect(), pos)
        }
    }
}

fn shortened(expr: DartExpr, operand: &str) -> DartExpr {
    match expr {
        DartExpr::Binary {
            op, left, right, ..
        } if op == "||" && is_shortcut(&left, operand) => *right,
        DartExpr::Binary {
            op,
            left,
            right,
            pos,
        } if op == "||" => DartExpr::Binary {
            op,
            left: Box::new(shortened(*left, operand)),
            right,
            pos,
        },
        other => other,
    }
}

/// The `==` of a class that has no family, its operand typed as the class.
fn own_equality(index: &ProjectIndex, class: &DartClass, method: &DartFn) -> Option<DartFn> {
    let alone = class.type_params.is_empty() && index.vtable_family(&class.name).is_none();
    let _operand = any_operand(method).filter(|_| alone)?;
    Some(typed(method, &class.name))
}

impl ProjectIndex {
    /// Whether `==` between two objects of `class` runs its own `==`.
    pub(super) fn compares_itself(&self, class: &str) -> bool {
        self.compares_with(class, class)
    }

    pub(super) fn has_type_parameters(&self, class: &str) -> bool {
        let declared = self.classes.get(class);
        declared.is_some_and(|(_, class)| !class.type_params.is_empty())
    }

    /// Whether `==` on an object held as `class` runs an `operator ==` that
    /// takes one held as `other`.
    pub(super) fn compares_with(&self, class: &str, other: &str) -> bool {
        let Some((_, declared)) = self.classes.get(class) else {
            return false;
        };
        let Some(root) = self.vtable_family(class) else {
            let mut methods = declared.methods.iter();
            return class == other
                && methods.any(|method| own_equality(self, declared, method).is_some());
        };
        self.vtable_family(other).as_ref() == Some(&root)
            && (declared.methods.iter().any(is_override) || self.has_equality_above(class))
    }

    /// Whether a class above `class` declares `operator ==`.
    pub(super) fn has_equality_above(&self, class: &str) -> bool {
        let ancestors = self.instantiated_ancestors(class).into_iter();
        let mut above = ancestors.filter(|(ancestor, _)| ancestor.name != class);
        above.any(|(ancestor, _)| ancestor.methods.iter().any(is_override))
    }
}

impl Lowerer<'_> {
    /// A method of `owner` as it is lowered when it is an `operator ==`.
    pub(super) fn receiver_typed_equality(
        &self,
        owner: Option<&str>,
        method: &DartFn,
    ) -> Option<DartFn> {
        let project = self.project?;
        let (_, class) = project.classes.get(owner?)?;
        own_equality(project, class, method)
    }
}
