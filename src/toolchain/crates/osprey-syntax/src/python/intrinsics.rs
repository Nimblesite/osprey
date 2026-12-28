//! Fiber, immutable-update and Result-default spelling preserves the shared
//! runtime contract.
//! Implements [FLAVOR-PYTHON-INTEROP], [FLAVOR-PYTHON-EXPRESSIONS],
//! [FLAVOR-PYTHON-FAMILY-TEST].
use super::context::{children, position, Lowerer, Result};
use crate::SyntaxError;
use osprey_ast::{Expr, FieldAssignment, NamedArgument, Stmt};
use tree_sitter::Node;

const ISINSTANCE_FORM: &str = "`isinstance` can only ask about `list` or `dict` here. Pass a value and one of those two names.";
const CALLABLE_ARITY: &str = "`callable` needs exactly one argument. Pass one.";
const FUNCTION_TAKEN: &str =
    "`callable` cannot tell functions from this program's own `Function`. Rename `Function`.";

impl Lowerer<'_> {
    pub(super) fn fiber_intrinsic(&mut self, node: Node<'_>, name: &str) -> Result<Option<Expr>> {
        if name == "update" {
            return self.update(node).map(Some);
        }
        if name == "unwrap_or" {
            return self.unwrap_or(node).map(Some);
        }
        if matches!(name, "isinstance" | "callable") {
            return self.family_question(node, name).map(Some);
        }
        if !matches!(
            name,
            "spawn" | "await_fiber" | "yield_fiber" | "send" | "recv"
        ) {
            return Ok(None);
        }
        let (args, named) = self.arguments(Self::field(node, "arguments")?)?;
        if name == "spawn" {
            return self.spawn(node, args, named).map(Some);
        }
        if !named.is_empty() {
            return self.unsupported(node);
        }
        self.fiber_call(node, name, &args).map(Some)
    }

    /// `isinstance(x, list)`, `isinstance(x, dict)` and `callable(x)` ask which
    /// family a value belongs to when it runs.
    fn family_question(&mut self, node: Node<'_>, name: &str) -> Result<Expr> {
        let arguments = children(Self::field(node, "arguments")?);
        let (value, family) = match (name, arguments.as_slice()) {
            ("callable", [value]) => (*value, "Function"),
            ("isinstance", [value, class]) => (*value, self.collection_family(*class)?),
            ("callable", _) => return Err(Self::error(node, CALLABLE_ARITY)),
            _ => return Err(Self::error(node, ISINSTANCE_FORM)),
        };
        let at = position(node);
        if name == "callable" {
            let _ = self.callable_question.get_or_insert(at);
        }
        Ok(crate::desugar::family_test(self.expr(value)?, family, at))
    }

    fn collection_family(&self, class: Node<'_>) -> Result<&'static str> {
        let name = self.text(class);
        match name {
            "list" if self.lookup(name).is_none() => Ok("List"),
            "dict" if self.lookup(name).is_none() => Ok("Map"),
            _ => Err(Self::error(class, ISINSTANCE_FORM)),
        }
    }

    /// A class named `Function`, wherever the file declares it, takes the name of
    /// the family that `callable` asks about ([TYPE-ANY-FAMILY]).
    pub(super) fn check_callable_family(&mut self) {
        let question = self.callable_question;
        if let Some(position) = question.filter(|_| self.lookup("Function").is_some()) {
            self.errors.push(SyntaxError {
                message: FUNCTION_TAKEN.to_owned(),
                position,
            });
        }
    }

    fn fiber_call(&self, node: Node<'_>, name: &str, args: &[Expr]) -> Result<Expr> {
        match (name, args) {
            ("await_fiber", [fiber]) => Ok(Expr::Await(Box::new(fiber.clone()))),
            ("yield_fiber", []) => Ok(Expr::Yield(None)),
            ("yield_fiber", [value]) => Ok(Expr::Yield(Some(Box::new(value.clone())))),
            ("recv", [channel]) => Ok(Expr::Recv(Box::new(channel.clone()))),
            ("send", [channel, value]) => Ok(Expr::Send {
                channel: Box::new(channel.clone()),
                value: Box::new(value.clone()),
            }),
            _ => self.unsupported(node),
        }
    }

    fn spawn(&self, node: Node<'_>, args: Vec<Expr>, named: Vec<NamedArgument>) -> Result<Expr> {
        let Ok([work]) = <[Expr; 1]>::try_from(args) else {
            return self.unsupported(node);
        };
        let body = Expr::call(work, Vec::new());
        match <[NamedArgument; 1]>::try_from(named) {
            Err(named) if named.is_empty() => Ok(spawn_with(body, None)),
            Ok([budget]) if budget.name == "deadline" => Ok(spawn_with(body, Some(budget.value))),
            Ok([token]) if token.name == "daemon" => {
                Ok(crate::desugar::spawn_daemon(token.value, body, None))
            }
            _ => self.unsupported(node),
        }
    }

    /// `unwrap_or(result, fallback)` is Default `result ?: fallback`: the
    /// fallback is the Error arm, evaluated only when there is no value.
    fn unwrap_or(&mut self, node: Node<'_>) -> Result<Expr> {
        let (args, named) = self.arguments(Self::field(node, "arguments")?)?;
        match (args.as_slice(), named.is_empty()) {
            ([result, fallback], true) => Ok(crate::desugar::result_default(
                result.clone(),
                fallback.clone(),
            )),
            _ => self.unsupported(node),
        }
    }

    fn update(&mut self, node: Node<'_>) -> Result<Expr> {
        let (args, named) = self.arguments(Self::field(node, "arguments")?)?;
        let [record] = args.as_slice() else {
            return self.unsupported(node);
        };
        let fields = super::expressions::fields(named);
        let Expr::Identifier(name) = record else {
            return Ok(self.bound_update(node, record.clone(), fields));
        };
        Ok(Expr::Update {
            record: name.clone(),
            fields,
        })
    }

    /// Bind an arbitrary record expression once, then update the binding: the
    /// canonical `Expr::Update` names a record variable, never an expression
    /// ([TYPE-RECORD-UPDATE]).
    fn bound_update(&mut self, node: Node<'_>, record: Expr, fields: Vec<FieldAssignment>) -> Expr {
        let name = self.fresh("upd");
        crate::desugar::block(
            vec![Stmt::Let {
                name: name.clone(),
                mutable: false,
                ty: None,
                value: record,
                doc: None,
                position: None,
            }],
            Some(Box::new(Expr::Update {
                record: name,
                fields,
            })),
            Some(position(node)),
        )
    }
}

/// `spawn(work)` or `spawn(work, deadline=ms)`: the plain fiber forms.
fn spawn_with(body: Expr, deadline: Option<Expr>) -> Expr {
    Expr::Spawn {
        body: Box::new(body),
        deadline: deadline.map(Box::new),
    }
}
