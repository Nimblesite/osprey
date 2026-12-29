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
            let imported = self.names_imported(statement);
            found.extend(imported.map(|name| (name, Callee::Declared(None))));
            let Some((name, callee)) = self.callee_bound(statement, &found) else {
                continue;
            };
            let once = counts.get(&name).is_none_or(|count| *count == 1);
            let callee = if once { callee } else { Callee::Value(None) };
            drop(found.insert(name, callee));
        }
        found
    }

    /// The names that an import `statement` binds.
    fn names_imported<'s>(&'s self, statement: Node<'s>) -> impl Iterator<Item = String> + 's {
        let import = statement.kind() == "import_from_statement";
        let parts = children(statement).into_iter().skip(1);
        let names = parts.map(|part| part.child_by_field_name("alias").unwrap_or(part));
        names
            .filter(move |_| import)
            .map(|name| self.text(name).to_owned())
    }

    /// The definition or assignment that `statement` is.
    fn bare(statement: Node<'_>) -> Option<Node<'_>> {
        match statement.kind() {
            "decorated_definition" => statement.child_by_field_name("definition"),
            "expression_statement" => statement.named_child(0),
            _ => Some(statement),
        }
    }

    /// `above` holds what the statements before this one bind.
    fn callee_bound(
        &self,
        statement: Node<'_>,
        above: &BTreeMap<String, Callee>,
    ) -> Option<(String, Callee)> {
        let node = Self::bare(statement)?;
        let of = |name: &str| node.child_by_field_name(name);
        let (name, callee) = match node.kind() {
            "function_definition" => (of("name")?, Callee::Declared(self.parameter_names(node))),
            "class_definition" => (of("name")?, Callee::Declared(self.field_names(of("body")?))),
            "assignment" => (of("left")?, self.callee_assigned(of("right"), above)),
            _ => return None,
        };
        (name.kind() == "identifier").then(|| (self.text(name).to_owned(), callee))
    }

    /// What `name` stands for when it is called here. A name that no scope of
    /// the file binds is a builtin's.
    fn callee_named(&self, name: &str) -> Callee {
        self.callee_bound_to(name).unwrap_or(Callee::Declared(None))
    }

    /// What a name given `value` stands for: a builtin under a second name, or
    /// a function value, with its parameters when this file says them.
    fn callee_assigned(&self, value: Option<Node<'_>>, above: &BTreeMap<String, Callee>) -> Callee {
        match value {
            Some(value) if value.kind() == "identifier" => {
                let name = self.text(value);
                let here = above
                    .get(name)
                    .cloned()
                    .or_else(|| self.callee_bound_to(name));
                here.map_or(Callee::Declared(None), Callee::into_value)
            }
            Some(value) if value.kind() == "lambda" => Callee::Value(self.parameter_names(value)),
            _ => Callee::Value(None),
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
        (node, callee): (Node<'_>, &mut Expr),
        mut written: Arguments,
        ran: &mut Vec<Stmt>,
    ) -> Result<Arguments> {
        if written.1.is_empty() {
            return Ok(written);
        }
        let function = Self::field(node, "function")?;
        let known = self.callee(function);
        let (Callee::Declared(names) | Callee::Value(names)) = &known;
        let ordered = names.as_deref().map(|names| in_order(names, &written));
        if ordered != Some(true) {
            self.in_turn(calling(node, callee, &mut written)?, node, ran);
        }
        let placed = known.placed(self.text(function), written);
        placed.map_err(|why| Self::error(node, why))
    }

    /// Binds what the `calling` parts of the call `node` answer, in the order they
    /// are written. The last one runs last anyway.
    fn in_turn(&mut self, mut calling: Vec<&mut Expr>, node: Node<'_>, ran: &mut Vec<Stmt>) {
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
    }
}

/// The receiver and the arguments of the call `node` that call something, in the
/// order they are written. What calls nothing can run at any time.
fn calling<'e>(
    node: Node<'_>,
    callee: &'e mut Expr,
    (positional, named): &'e mut Arguments,
) -> Result<Vec<&'e mut Expr>> {
    let receiver = match callee {
        Expr::FieldAccess { target, .. } => Some(target.as_mut()),
        _ => None,
    };
    let receiver = receiver
        .into_iter()
        .zip([Lowerer::field(node, "function")?]);
    let arguments = children(Lowerer::field(node, "arguments")?);
    // `range(3)` has got an argument that isn't written, and has no names.
    let named = named.iter_mut().map(|one| &mut one.value);
    let values = positional.iter_mut().chain(named).zip(arguments);
    let parts = receiver.chain(values).filter(|(_, node)| calls(*node));
    Ok(parts.map(|(value, _)| value).collect())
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

impl Callee {
    fn into_value(self) -> Self {
        let (Self::Declared(names) | Self::Value(names)) = self;
        Self::Value(names)
    }

    /// The arguments as Osprey passes them, or why it can't.
    fn placed(self, function: &str, written: Arguments) -> std::result::Result<Arguments, String> {
        match self {
            Self::Declared(_) => Ok(written),
            // The checker refuses these: no value takes a part of its arguments by name.
            Self::Value(None) if !written.0.is_empty() => Ok(written),
            Self::Value(Some(names)) => in_place(function, &names, written),
            Self::Value(None) => Err(format!("`{function}` is a function value, and nothing here says what its parameters are called. Pass its arguments by position.")),
        }
    }
}

/// The arguments of a function value, each in the place of the parameter it names.
fn in_place(
    function: &str,
    parameters: &[String],
    (mut positional, mut named): Arguments,
) -> std::result::Result<Arguments, String> {
    let (filled, open) = parameters.split_at(positional.len().min(parameters.len()));
    let twice = filled.iter().find(|name| place(name, &named).is_some());
    if let Some(name) = twice {
        return Err(passed_twice(name, function));
    }
    if let Some(extra) = named.iter().find(|one| !parameters.contains(&one.name)) {
        return Err(no_parameter(function, &extra.name, parameters));
    }
    for name in open {
        let missing = || format!("This call passes no `{name}` to `{function}`. Pass it.");
        positional.push(named.remove(place(name, &named).ok_or_else(missing)?).value);
    }
    Ok((positional, named))
}

/// Where the argument for the parameter `name` is.
fn place(name: &str, named: &[NamedArgument]) -> Option<usize> {
    named.iter().position(|argument| argument.name == name)
}

fn passed_twice(name: &str, function: &str) -> String {
    format!("This call passes `{name}` to `{function}` twice. Pass it once.")
}

fn no_parameter(function: &str, name: &str, parameters: &[String]) -> String {
    let quoted: Vec<_> = parameters.iter().map(|name| format!("`{name}`")).collect();
    let known = quoted.join(", ");
    format!("`{function}` has no parameter `{name}`. Its parameters are {known}.")
}
