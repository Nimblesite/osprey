//! What a `throw` carries ([FLAVOR-DART-THROW]). Osprey erases the thrown
//! object to `any`, which keeps its fields and forgets its class, so a caught
//! object could not say what Dart's `toString` answers. The `throw` knows the
//! object's static type, so it sends the object's text along with it, and a
//! `catch` shows the exception it names by that text.
use super::ast::{DartExpr, DartStmt, DartType};
use super::lower::Lowerer;
use super::nullable::raise_string;
use osprey_ast::{Expr, Position, Stmt, SymbolPath};

/// The declarations `dart_core::Errors` holds for a thrown object. `told` is
/// the text of what a `throw` carries, and `shown` the same for a report.
pub(super) fn module_source() -> String {
    format!("{THROWN_SOURCE}{:?}\n", super::show::NO_TEXT)
}

const THROWN_SOURCE: &str = "    \
    export type Thrown = Thrown { thrownValue: any, thrownClass: string, thrownText: string }\n    \
    export fn thrown(value: any, class: string, text: string) -> any = Thrown { thrownValue: value, thrownClass: class, thrownText: text }\n    \
    export fn unwrapped(payload: any) -> any = match payload { it: Thrown => it.thrownValue _ => payload }\n    \
    export fn thrownClass(payload: any) -> string = match payload { it: Thrown => it.thrownClass _ => \"\" }\n    \
    export fn told(payload: any) -> Result<string, string> = match payload { it: Thrown => Success { value: it.thrownText } _ => Core::dartText(payload) }\n    \
    export fn shown(payload: any) -> string = told(payload) ?: ";

/// The object being thrown, bound to be read twice.
const THROWN: &str = "__dart#thrown";

/// Prefixes the name a `catch` gives an exception: what the `throw` carried.
const PAYLOAD_OF: &str = "__dart#payload_of_";

/// Types whose values a `throw` carries as they are: Osprey shows them as Dart
/// does, or nothing says what they are.
const CARRIED_BARE: [&str; 8] = [
    "String", "string", "int", "double", "num", "bool", "Object", "dynamic",
];

fn call(function: &str, arguments: Vec<Expr>) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Path(SymbolPath::new([
            "dart_core",
            "Errors",
            function,
        ]))),
        arguments,
        named_arguments: Vec::new(),
    }
}

/// Whether the object `payload` carries is one of the classes `stored`. With
/// `unsaid`, so is one whose class the `throw` could not name.
pub(super) fn is_stored(payload: Expr, mut stored: Vec<String>, unsaid: bool) -> Expr {
    stored.extend(unsaid.then(String::new));
    let class = call("thrownClass", vec![payload]);
    super::lower_runtime_type::match_tag(class, stored, false)
}

/// Throws `error`, a name bound to an error of a core class.
pub(super) fn raise_core_error(error: Expr) -> Expr {
    let text = Expr::FieldAccess {
        target: Box::new(error.clone()),
        field: super::core_errors::SHOWN_AS.to_owned(),
    };
    raise_string(call("thrown", vec![error, Expr::Str(String::new()), text]))
}

/// The text of the object `payload` carries, for a report.
pub(super) fn shown(payload: Expr) -> Expr {
    call("shown", vec![payload])
}

fn named(ty: &DartType) -> Option<&str> {
    match ty {
        DartType::Named { name, .. } => Some(name),
        _ => None,
    }
}

impl Lowerer<'_> {
    /// `throw value`: the object with its text, or, for the exception a
    /// `catch` named, what the first `throw` carried.
    pub(super) fn lower_throw(&mut self, value: &DartExpr) -> Expr {
        self.raises_null_check = true;
        if let Some((payload, _)) = self.caught_payload(value) {
            return raise_string(payload);
        }
        let ty = self.thrown_type(value).filter(
            |ty| matches!(ty, DartType::Named { name, .. } if !CARRIED_BARE.contains(&name.as_str())),
        );
        let lowered = self.lower_expr(value);
        let Some(ty) = ty else {
            return raise_string(super::faults::carried(lowered));
        };
        let object = super::show::interpolate(DartExpr::Ident(THROWN.to_owned()));
        let text = self.with_promoted(THROWN, &ty, |this| this.lower_expr(&object));
        let object = Expr::Identifier(THROWN.to_owned());
        let class = Expr::Str(self.stored_class(&ty).unwrap_or_default().to_owned());
        let carried = call("thrown", vec![object, class, text]);
        Expr::Block {
            statements: vec![super::lower_forms::let_stmt(THROWN, lowered, None)],
            value: Some(Box::new(raise_string(carried))),
            position: None,
        }
    }

    /// The class of `ty`, when a mutable store holds its objects.
    fn stored_class<'t>(&self, ty: &'t DartType) -> Option<&'t str> {
        named(ty).filter(|name| self.is_mutable_class(name))
    }

    /// The static type of a thrown object; of a generic class it may be the
    /// class alone.
    fn thrown_type(&self, value: &DartExpr) -> Option<DartType> {
        self.expression_type_hint(value).or_else(|| {
            let DartExpr::Call { callee, pos, .. } = value else {
                return None;
            };
            let DartExpr::Ident(name) = callee.as_ref() else {
                return None;
            };
            let (_, class) = self.project?.classes.get(name)?;
            let shows = class.methods.iter().any(|method| method.name == "toString");
            (shows && !self.is_local(name))
                .then_some(super::lower_context::named_dart_type(name, *pos))
        })
    }

    /// Remembers that the `catch` variable `name`, of type `ty`, holds what
    /// `payload` carries, unless `body` gives it another value.
    pub(super) fn remember_payload(
        &mut self,
        name: &str,
        ty: &DartType,
        payload: &str,
        (body, pos): (&[DartStmt], Position),
    ) -> Option<Stmt> {
        if super::branch_effects::assigns(body, name) {
            return None;
        }
        let kept = format!("{PAYLOAD_OF}{name}");
        drop(self.bindings.insert(kept.clone(), Some(ty.clone())));
        let payload = Expr::Identifier(payload.to_owned());
        Some(super::lower_forms::let_stmt(&kept, payload, Some(pos)))
    }

    /// Another local called `name` now hides a `catch` variable.
    pub(super) fn forget_payload(&mut self, name: &str) {
        drop(self.bindings.remove(&format!("{PAYLOAD_OF}{name}")));
    }

    /// What the `throw` carried, and the type the `catch` gives it, when
    /// `expr` is the variable of one and nothing has narrowed it since.
    pub(super) fn caught_payload(&self, expr: &DartExpr) -> Option<(Expr, DartType)> {
        let DartExpr::Ident(name) = expr else {
            return None;
        };
        let kept = format!("{PAYLOAD_OF}{name}");
        let caught = self.bindings.get(&kept)?.clone()?;
        let now = self.bindings.get(name)?.as_ref()?;
        (named(now) == named(&caught)).then_some((Expr::Identifier(kept), caught))
    }

    /// The text of a `catch` variable whose clause does not say its class.
    pub(super) fn show_caught(&mut self, expr: &DartExpr) -> Option<Expr> {
        let (payload, ty) = self.caught_payload(expr)?;
        let told = self.names_core_error(&ty) && named(&ty) != Some("Exception")
            || named(&ty).is_some_and(|name| {
                super::lower_erased_test::scalar_name(&ty).is_some()
                    || self.project.is_some_and(|index| {
                        index.classes.contains_key(name) || index.enum_members.contains_key(name)
                    })
            });
        if told {
            return None;
        }
        self.raises_null_check = true;
        let text = call("told", vec![payload]);
        Some(super::nullable::checked_result(
            text,
            super::show::NO_TEXT,
            None,
        ))
    }
}
