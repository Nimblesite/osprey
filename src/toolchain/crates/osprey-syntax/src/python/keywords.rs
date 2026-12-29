//! Keyword arguments ([FLAVOR-PYTHON-FUNCTIONS]). Python runs the arguments of
//! a call as they are written and gives each to the parameter it names. Osprey
//! puts them in the order of the parameters before it runs them, so a call that
//! writes them in another order binds what they answer first. And Osprey calls
//! a function value by place, so its keywords are put in place here, or refused.
use super::context::{children, position, Lowerer, Result};
use osprey_ast::{Expr, NamedArgument, Stmt};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// What the file says about something that is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Callee {
    /// A `def` or a record, with its parameters or fields when it is in this
    /// file. Osprey binds its keywords by name.
    Declared(Option<Vec<String>>),
    /// A function value, with its parameters when it can only be one lambda.
    Value(Option<Vec<String>>),
}

/// A call's positional arguments, and the named ones after them.
type Arguments = (Vec<Expr>, Vec<NamedArgument>);

impl Lowerer<'_> {
    /// What each name that the statements of `body` bind stands for when it is
    /// called. `counts` holds how often each name is assigned.
    pub(super) fn callees(
        &self,
        body: Node<'_>,
        counts: &BTreeMap<String, usize>,
    ) -> BTreeMap<String, Callee> {
        let mut found = BTreeMap::new();
        for statement in children(body) {
            let Some((name, callee)) = self.callee_bound(statement) else {
                continue;
            };
            let once = counts.get(&name).is_none_or(|count| *count == 1);
            let callee = if once { callee } else { Callee::Value(None) };
            drop(found.insert(name, callee));
        }
        found
    }

    fn callee_bound(&self, statement: Node<'_>) -> Option<(String, Callee)> {
        let node = match statement.kind() {
            "decorated_definition" => statement.child_by_field_name("definition")?,
            "expression_statement" => statement.named_child(0)?,
            _ => statement,
        };
        let of = |name: &str| node.child_by_field_name(name);
        match node.kind() {
            "function_definition" => Some((
                self.text(of("name")?).to_owned(),
                Callee::Declared(self.parameter_names(node)),
            )),
            "class_definition" => Some((
                self.text(of("name")?).to_owned(),
                Callee::Declared(self.field_names(of("body")?)),
            )),
            "assignment" => {
                let value = of("right").filter(|right| right.kind() == "lambda");
                Some((
                    self.text(of("left").filter(|left| left.kind() == "identifier")?)
                        .to_owned(),
                    Callee::Value(value.and_then(|lambda| self.parameter_names(lambda))),
                ))
            }
            _ => None,
        }
    }

    /// The names of a function's parameters, or `None` when one has none.
    fn parameter_names(&self, function: Node<'_>) -> Option<Vec<String>> {
        let Some(parameters) = function.child_by_field_name("parameters") else {
            return Some(Vec::new());
        };
        children(parameters)
            .into_iter()
            .map(|parameter| {
                let name = match parameter.kind() {
                    "identifier" => parameter,
                    "typed_parameter" => parameter.named_child(0)?,
                    _ => return None,
                };
                (name.kind() == "identifier").then(|| self.text(name).to_owned())
            })
            .collect()
    }

    /// The names of a record's fields, in the order the class writes them.
    fn field_names(&self, body: Node<'_>) -> Option<Vec<String>> {
        children(body)
            .into_iter()
            .filter(|statement| statement.kind() == "expression_statement")
            .filter_map(|statement| statement.named_child(0))
            .filter(|field| field.kind() == "assignment")
            .map(|field| {
                let name = field.child_by_field_name("left")?;
                (name.kind() == "identifier").then(|| self.text(name).to_owned())
            })
            .collect()
    }

    /// `function(arguments)`, where the call names some of its arguments.
    fn callee(&self, function: Node<'_>) -> Callee {
        match function.kind() {
            "parenthesized_expression" => function
                .named_child(0)
                .map_or(Callee::Value(None), |inner| self.callee(inner)),
            "identifier" => self.callee_named(self.text(function)),
            "lambda" => Callee::Value(self.parameter_names(function)),
            // A method, a function of a module or one with type arguments.
            "attribute" | "subscript" => Callee::Declared(None),
            _ => Callee::Value(None),
        }
    }

    /// The arguments of the call `node` in an order that Osprey and Python agree
    /// on, with what has to run before the call in `ran`.
    pub(super) fn keywords(
        &mut self,
        node: Node<'_>,
        callee: &mut Expr,
        written: Arguments,
        ran: &mut Vec<Stmt>,
    ) -> Result<Arguments> {
        if written.1.is_empty() {
            return Ok(written);
        }
        let function = Self::field(node, "function")?;
        let (names, value) = match self.callee(function) {
            Callee::Declared(names) => (names, false),
            Callee::Value(names) => (names, true),
        };
        let in_order = names
            .as_deref()
            .is_some_and(|names| in_order(names, &written));
        let written = if in_order {
            written
        } else {
            self.in_turn(node, callee, written, ran)?
        };
        match names {
            _ if !value => Ok(written),
            Some(names) => in_place(node, self.text(function), &names, written),
            None => Err(Self::error(
                node,
                format!(
                    "`{}` is a function value, and nothing here says what its parameters are called. Pass its arguments by position.",
                    self.text(function)
                ),
            )),
        }
    }

    /// Binds what the receiver and the arguments answer, in the order they are
    /// written. What calls nothing can run at any time, and the last call runs
    /// last anyway.
    fn in_turn(
        &mut self,
        node: Node<'_>,
        callee: &mut Expr,
        (mut positional, mut named): Arguments,
        ran: &mut Vec<Stmt>,
    ) -> Result<Arguments> {
        let receiver = match callee {
            Expr::FieldAccess { target, .. } => Some(target.as_mut()),
            _ => None,
        };
        let function = Self::field(node, "function")?;
        let written = receiver.map(|receiver| (receiver, calls(function)));
        let arguments = children(Self::field(node, "arguments")?);
        // `range(3)` has got an argument that isn't written, and has no names.
        let values = positional
            .iter_mut()
            .chain(named.iter_mut().map(|one| &mut one.value));
        let mut calling: Vec<&mut Expr> = written
            .into_iter()
            .chain(values.zip(arguments.into_iter().map(calls)))
            .filter_map(|(value, calls)| calls.then_some(value))
            .collect();
        let _ = calling.pop();
        for value in calling {
            let name = self.fresh("argument");
            let answer = std::mem::replace(value, Expr::Identifier(name.clone()));
            ran.push(Stmt::Let {
                name,
                mutable: false,
                ty: None,
                value: answer,
                doc: None,
                position: Some(position(node)),
            });
        }
        Ok((positional, named))
    }
}

/// Whether running the expression `node` calls something. A lambda only does
/// when it is called itself.
fn calls(node: Node<'_>) -> bool {
    node.kind() == "call" || (node.kind() != "lambda" && children(node).into_iter().any(calls))
}

/// `value` after the statements that have to run first.
pub(super) fn after(ran: Vec<Stmt>, value: Expr, node: Node<'_>) -> Expr {
    if ran.is_empty() {
        return value;
    }
    Expr::Block {
        statements: ran,
        value: Some(Box::new(value)),
        position: Some(position(node)),
    }
}

/// Whether the names of a call follow its positional arguments in the order of
/// the parameters.
fn in_order(parameters: &[String], (positional, named): &Arguments) -> bool {
    let rest = parameters.iter().skip(positional.len());
    rest.zip(named)
        .all(|(name, argument)| *name == argument.name)
}

/// The arguments of a function value, each in the place of the parameter it names.
fn in_place(
    node: Node<'_>,
    function: &str,
    parameters: &[String],
    (mut positional, mut named): Arguments,
) -> Result<Arguments> {
    let filled = parameters.iter().take(positional.len());
    if let Some(twice) = filled
        .into_iter()
        .find(|name| named.iter().any(|a| a.name == **name))
    {
        return Err(Lowerer::error(
            node,
            format!("This call passes `{twice}` to `{function}` twice. Pass it once."),
        ));
    }
    for name in parameters.iter().skip(positional.len()) {
        let Some(at) = named.iter().position(|argument| argument.name == *name) else {
            return Err(Lowerer::error(
                node,
                format!("This call passes no `{name}` to `{function}`. Pass it."),
            ));
        };
        positional.push(named.remove(at).value);
    }
    match named.first() {
        None => Ok((positional, named)),
        Some(extra) => Err(Lowerer::error(
            node,
            format!(
                "`{function}` has no parameter `{}`. Its parameters are {}.",
                extra.name,
                parameters
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}
