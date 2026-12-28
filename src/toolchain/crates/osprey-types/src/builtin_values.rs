//! A builtin used as a value is the function that forwards to it: `let say =
//! print` means `let say = (x) => print(x)`. The rewrite runs before checking
//! and code generation, so a second name, a record field, a list element and an
//! argument all behave as they do for a function the program declares, and carry
//! the builtin's own types, effects and faults. A plain second name
//! stands for the builtin wherever it is used, so a lazy `map` stays one pipeline.
//! A call that names a builtin's parameters passes them in their own order, and
//! one that gives a declared function its first arguments by place and the rest
//! by name passes them all by place [CALL-ARGUMENTS].
//! Left as written: the builtin in a call, and one handed to a builtin's own
//! callback parameter, which is lowered in place. Implements [BUILTIN-VALUES].
use crate::ty::Type;
use osprey_ast::mutate::{children_mut, statement_children_mut};
use osprey_ast::{
    AstNode, Expr, ImportSelection, MatchArm, NamedArgument, Parameter, Position, Program, Stmt,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// `program` with every builtin used as a value written out as a function and
/// every partly named call by place; `program` itself when it has neither.
pub(crate) fn elaborate(program: Cow<'_, Program>) -> Cow<'_, Program> {
    if !needs_elaboration(&program) {
        return program;
    }
    let mut elaborated = program.into_owned();
    let mut scope = Forwarders::default();
    scope.file(&mut elaborated.statements);
    let statements = &mut elaborated.statements;
    statements.retain(|statement| scope.needs(statement));
    Cow::Owned(elaborated)
}

/// Whether some call is partly named, or some builtin's name stands anywhere but
/// in front of its arguments. A
/// binding of that name also counts; the scoped rewrite tells them apart.
fn needs_elaboration(program: &Program) -> bool {
    let mut pending: Vec<_> = program.statements.iter().map(AstNode::Statement).collect();
    while let Some(node) = pending.pop() {
        match node {
            AstNode::Expression(Expr::Identifier(name)) if parameters(name).is_some() => {
                return true;
            }
            AstNode::Expression(Expr::Call {
                function,
                arguments,
                named_arguments,
            }) => {
                let callee = builtin_name(function).is_some();
                if !named_arguments.is_empty() && (callee || !arguments.is_empty()) {
                    return true;
                }
                let mut children = Vec::new();
                node.for_each_child(|child| children.push(child));
                pending.extend(children.into_iter().skip(usize::from(callee)));
            }
            _ => node.for_each_child(|child| pending.push(child)),
        }
    }
    false
}

/// The parameter types of the builtin function `name`.
fn parameters(name: &str) -> Option<&'static [Type]> {
    match &crate::builtins::builtins().get(name)?.ty {
        Type::Fun { params, .. } => Some(params),
        _ => None,
    }
}

/// The builtin function `expression` names, with or without type arguments.
fn builtin_name(expression: &Expr) -> Option<&str> {
    match expression {
        Expr::Identifier(name) => parameters(name).map(|_| name.as_str()),
        Expr::TypeApply { function, .. } => builtin_name(function),
        _ => None,
    }
}

/// What a name the program binds stands for.
enum Binding {
    Value,
    /// A second name for this builtin.
    Builtin(String),
    /// A declared function with these parameters.
    Function(Vec<String>),
}

/// The name `callee` calls, with or without type arguments.
fn function_name(callee: &Expr) -> Option<&str> {
    match callee {
        Expr::Identifier(name) => Some(name),
        Expr::TypeApply { function, .. } => function_name(function),
        _ => None,
    }
}

/// The names the program binds around the expression being rewritten: a binding
/// of a builtin's name hides the builtin, and one that only names a builtin
/// again holds which.
#[derive(Default)]
struct Forwarders {
    bound: HashMap<String, Vec<Binding>>,
    order: Vec<String>,
    /// Second names still used where a binding hides the builtin itself.
    needed: HashSet<String>,
    written: u32,
}

impl Forwarders {
    fn bind(&mut self, name: &str) {
        self.bind_to(name, Binding::Value);
    }

    fn bind_to(&mut self, name: &str, binding: Binding) {
        self.bound.entry(name.to_owned()).or_default().push(binding);
        self.order.push(name.to_owned());
    }

    fn binding(&self, name: &str) -> Option<&Binding> {
        self.bound.get(name).and_then(|bindings| bindings.last())
    }

    /// Run `walk` in a scope of its own, whose bindings end with it.
    fn nested(&mut self, walk: impl FnOnce(&mut Self)) {
        let depth = self.order.len();
        walk(self);
        for name in self.order.drain(depth..) {
            drop(self.bound.get_mut(&name).and_then(Vec::pop));
        }
    }

    fn builtin<'e>(&self, expression: &'e Expr) -> Option<&'e str> {
        builtin_name(expression).filter(|name| self.binding(name).is_none())
    }

    /// The builtin a call of `name` reaches through a second name for it.
    fn renamed(&self, name: &str) -> Option<&String> {
        let Binding::Builtin(builtin) = self.binding(name)? else {
            return None;
        };
        self.binding(builtin).is_none().then_some(builtin)
    }

    /// The builtin that a `let` gives a second name. One that is annotated or
    /// reassigned is a value of its own type, not a name.
    fn alias(&self, statement: &Stmt) -> Binding {
        let Stmt::Let {
            mutable: false,
            ty: None,
            value: value @ Expr::Identifier(name),
            ..
        } = statement
        else {
            return Binding::Value;
        };
        let direct = self.builtin(value).map(ToOwned::to_owned);
        let builtin = direct.or_else(|| self.renamed(name).cloned());
        builtin.map_or(Binding::Value, Binding::Builtin)
    }

    /// Put the builtin itself where the program wrote a second name for it.
    fn restore(&mut self, expression: &mut Expr) {
        match expression {
            Expr::TypeApply { function, .. } => self.restore(function),
            Expr::Identifier(name) => {
                if let Some(builtin) = self.renamed(name).cloned() {
                    *name = builtin;
                } else if matches!(self.binding(name), Some(Binding::Builtin(_))) {
                    let _ = self.needed.insert(name.clone());
                }
            }
            _ => {}
        }
    }

    /// Whether `statement` is still needed. A forwarder to a builtin that reads
    /// its own call would be refused for what nobody wrote, so it goes once
    /// every use of its name became the builtin.
    fn needs(&self, statement: &Stmt) -> bool {
        let Stmt::Let {
            name,
            value: Expr::Lambda { body, position, .. },
            ..
        } = statement
        else {
            return true;
        };
        let Expr::Call { function, .. } = body.as_ref() else {
            return true;
        };
        self.needed.contains(name)
            || position.is_none_or(|at| at.line != 0)
            || builtin_name(function).is_none_or(|name| !crate::builtins::reads_its_call(name))
    }

    /// File, namespace and module members see each other wherever they stand.
    fn file(&mut self, statements: &mut [Stmt]) {
        for statement in &*statements {
            self.declare(statement);
        }
        for statement in statements {
            self.statement(statement);
        }
    }

    fn declare(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Let { name, .. } => self.bind_to(name, self.alias(statement)),
            Stmt::Function {
                name, parameters, ..
            } => {
                let names = parameters.iter().map(|parameter| parameter.name.clone());
                self.bind_to(name, Binding::Function(names.collect()));
            }
            Stmt::Extern {
                name, parameters, ..
            } => {
                let names = parameters.iter().map(|parameter| parameter.name.clone());
                self.bind_to(name, Binding::Function(names.collect()));
            }
            Stmt::Type { variants, .. } => {
                for variant in variants {
                    self.bind(&variant.name);
                }
            }
            Stmt::Import(import) => {
                if let ImportSelection::Members(members) = &import.selection {
                    for member in members {
                        self.bind(member.alias.as_ref().unwrap_or(&member.name));
                    }
                }
            }
            _ => {}
        }
    }

    fn statement(&mut self, statement: &mut Stmt) {
        match statement {
            Stmt::Function {
                parameters, body, ..
            } => self.function(parameters, body),
            Stmt::Namespace { body, .. } => self.nested(|scope| scope.file(body)),
            Stmt::Module { body, .. } => self.nested(|scope| {
                for item in &*body {
                    scope.declare(&item.declaration);
                }
                for item in body {
                    scope.statement(&mut item.declaration);
                }
            }),
            _ => statement_children_mut(statement, &mut |value| self.expression(value)),
        }
    }

    fn function(&mut self, parameters: &[Parameter], body: &mut Expr) {
        self.nested(|scope| {
            for parameter in parameters {
                scope.bind(&parameter.name);
            }
            scope.expression(body);
        });
    }

    fn expression(&mut self, expression: &mut Expr) {
        self.restore(expression);
        if let Some(count) = self
            .builtin(expression)
            .and_then(parameters)
            .map(<[_]>::len)
        {
            self.forward(expression, count);
            return;
        }
        match expression {
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => {
                self.restore(function);
                let slots = self.builtin(function).and_then(parameters);
                if slots.is_none() {
                    self.expression(function);
                }
                self.place(function, arguments, named_arguments);
                self.arguments(slots.unwrap_or_default(), arguments, named_arguments);
            }
            Expr::MethodCall {
                target,
                method,
                arguments,
                named_arguments,
            } => {
                self.expression(target);
                let callee = Expr::Identifier(method.clone());
                let slots = self.builtin(&callee).and_then(parameters);
                let after_receiver = slots.and_then(|slots| slots.get(1..)).unwrap_or_default();
                self.arguments(after_receiver, arguments, named_arguments);
            }
            Expr::Lambda {
                parameters, body, ..
            } => self.function(parameters, body),
            Expr::Block {
                statements, value, ..
            } => self.block(statements, value.as_deref_mut()),
            Expr::Match { arms, .. } | Expr::Select { arms, .. } => {
                let mut arms = std::mem::take(arms);
                self.arms(&mut arms);
                // Only the scrutinee or the operands are left to visit.
                children_mut(expression, &mut |child| self.expression(child));
                if let Expr::Match { arms: slot, .. } | Expr::Select { arms: slot, .. } = expression
                {
                    *slot = arms;
                }
            }
            Expr::Handler { arms, .. } => {
                let mut arms = std::mem::take(arms);
                for arm in &mut arms {
                    self.nested(|scope| {
                        for name in &arm.params {
                            scope.bind(name);
                        }
                        scope.expression(&mut arm.body);
                    });
                }
                children_mut(expression, &mut |child| self.expression(child));
                if let Expr::Handler { arms: slot, .. } = expression {
                    *slot = arms;
                }
            }
            _ => children_mut(expression, &mut |child| self.expression(child)),
        }
    }

    /// Pass by place what a call of a builtin, or a partly named one of a
    /// declared function, names. A second name for a function is a value, whose
    /// parameters have no names.
    fn place(&self, callee: &Expr, arguments: &mut Vec<Expr>, named: &mut Vec<NamedArgument>) {
        if let Some(builtin) = self.builtin(callee) {
            place_named(builtin, arguments, named);
        } else if let Some(name) = function_name(callee).filter(|_| !arguments.is_empty())
            && let Some(Binding::Function(parameters)) = self.binding(name)
        {
            place_by_name(parameters, arguments, named);
        }
    }

    fn arms(&mut self, arms: &mut [MatchArm]) {
        for arm in arms {
            self.nested(|scope| {
                for name in arm.pattern.bound_names() {
                    scope.bind(&name);
                }
                scope.expression(&mut arm.body);
            });
        }
    }

    /// Named functions are visible throughout their block, a `let` after it.
    fn block(&mut self, statements: &mut Vec<Stmt>, value: Option<&mut Expr>) {
        self.nested(|scope| {
            for statement in &*statements {
                if matches!(statement, Stmt::Function { .. }) {
                    scope.declare(statement);
                }
            }
            for statement in &mut *statements {
                // Read before the value is rewritten, bound after it.
                let alias = scope.alias(statement);
                scope.statement(statement);
                if let Stmt::Let { name, .. } = statement {
                    scope.bind_to(name, alias);
                }
            }
            if let Some(value) = value {
                scope.expression(value);
            }
            statements.retain(|statement| scope.needs(statement));
        });
    }

    fn arguments(
        &mut self,
        slots: &[Type],
        arguments: &mut [Expr],
        named_arguments: &mut [NamedArgument],
    ) {
        for (index, argument) in arguments.iter_mut().enumerate() {
            self.restore(argument);
            let callback = matches!(slots.get(index), Some(Type::Fun { .. }));
            if !(callback && self.builtin(argument).is_some()) {
                self.expression(argument);
            }
        }
        for argument in named_arguments {
            self.expression(&mut argument.value);
        }
    }

    /// `(value0, …) => builtin(value0, …)` in place of the builtin's name.
    fn forward(&mut self, builtin: &mut Expr, count: usize) {
        let parameters: Vec<_> = (0..count)
            .map(|index| Parameter {
                name: format!("value{index}"),
                ty: None,
                inline_constraint: false,
            })
            .collect();
        let arguments = parameters
            .iter()
            .map(|parameter| Expr::Identifier(parameter.name.clone()))
            .collect();
        let function = std::mem::replace(builtin, Expr::Bool(false));
        // Inference keys a function value by its position; line 0 is no source line.
        let position = Position {
            line: 0,
            column: u32::MAX.saturating_sub(self.written),
        };
        self.written = self.written.saturating_add(1);
        *builtin = Expr::Lambda {
            parameters,
            return_type: None,
            body: Box::new(Expr::Call {
                function: Box::new(function),
                arguments,
                named_arguments: Vec::new(),
            }),
            position: Some(position),
        };
    }
}

/// Put the named arguments of a call of `builtin` after those given by place,
/// in the order of its parameters, where each parameter left is named once. Any
/// other call stays as written, for the checker to refuse. Implements
/// [CALL-ARGUMENTS].
pub fn place_named(builtin: &str, arguments: &mut Vec<Expr>, named: &mut Vec<NamedArgument>) {
    if let Some(parameters) = crate::builtin_docs::parameter_names(builtin)
        .filter(|_| !crate::builtins::takes_no_names(builtin))
    {
        place_by_name(&parameters, arguments, named);
    }
}

/// [`place_named`] for a function with these `parameters`.
fn place_by_name(parameters: &[String], arguments: &mut Vec<Expr>, named: &mut Vec<NamedArgument>) {
    let place = |argument: &NamedArgument| parameters.iter().position(|p| *p == argument.name);
    let mut places: Vec<_> = named.iter().map(place).collect();
    places.sort_unstable();
    let left = (arguments.len()..parameters.len()).map(Some);
    if places.into_iter().eq(left) {
        named.sort_by_key(place);
        arguments.extend(named.drain(..).map(|argument| argument.value));
    }
}

#[cfg(test)]
#[path = "builtin_values_tests.rs"]
mod tests;
