//! Clojure's special forms: the ones that are neither functions nor macros.
//! Implements [FLAVOR-CLOJURE-SPECIAL-FORMS].
use super::emit;
use super::form::{Form, Shape};
use super::functions;
use super::lower::{quoted, Lowerer, Recur};
use osprey_ast::{Expr, Position};

/// Exception classes a `catch` may name, and the runtime's name for each. The
/// empty name takes every error.
const CLASSES: &[(&str, &str)] = &[
    ("Throwable", ""),
    ("Exception", ""),
    ("RuntimeException", ""),
    ("ExceptionInfo", "ExceptionInfo"),
    ("ArithmeticException", "ArithmeticException"),
    ("ClassCastException", "ClassCastException"),
    ("IllegalArgumentException", "IllegalArgumentException"),
    ("IllegalStateException", "IllegalStateException"),
    ("IndexOutOfBoundsException", "IndexOutOfBoundsException"),
    ("NullPointerException", "NullPointerException"),
    ("NumberFormatException", "NumberFormatException"),
    (
        "UnsupportedOperationException",
        "UnsupportedOperationException",
    ),
];

/// Each class a `catch` can name, once.
pub(super) fn caught_classes() -> impl Iterator<Item = &'static str> {
    let named = CLASSES.iter().map(|(_, held)| *held);
    named.filter(|held| !held.is_empty())
}

fn class(name: &str) -> Option<&'static str> {
    let short = name.rsplit('.').next().unwrap_or(name);
    CLASSES
        .iter()
        .find(|(written, _)| *written == short)
        .map(|(_, held)| *held)
}

impl Lowerer<'_> {
    /// The special form `name`, or `None` when it is not one.
    pub(super) fn special(&mut self, name: &str, args: &[Form], pos: Position) -> Option<Expr> {
        Some(match name {
            "quote" => match args {
                [form] => quoted(form),
                _ => self.usage("(quote form)", pos),
            },
            "if" => self.branch(args, pos),
            "do" => self.body(args, pos),
            "let" | "let*" => self.binds(args, pos),
            "fn" | "fn*" => self.function(args, pos),
            "loop" | "loop*" => self.repeats(args, pos),
            "recur" => self.again(args, pos),
            "try" => self.attempt(args, pos),
            "throw" => match args {
                [value] => {
                    let value = self.inner(value);
                    emit::kernel("throwIt", vec![value])
                }
                _ => self.usage("(throw exception)", pos),
            },
            "comment" => emit::nil(),
            ".getMessage" => self.named("ex-message", args, pos),
            "def" | "defn" | "defn-" | "declare" | "ns" | "require" => self.refuse(
                pos,
                format!(
                    "`{name}` stands inside another form. Move it to the top level of the file."
                ),
            ),
            _ => return self.constructed(name, args, pos),
        })
    }

    fn named(&mut self, name: &str, args: &[Form], pos: Position) -> Expr {
        self.tail(&Form::call(name, args.to_vec(), pos))
    }

    /// `(Exception. "message")`.
    fn constructed(&mut self, name: &str, args: &[Form], pos: Position) -> Option<Expr> {
        let class = class(name.strip_suffix('.')?)?;
        let class = if class.is_empty() { "Exception" } else { class };
        let message = match args {
            [] => emit::nil(),
            [message] => self.inner(message),
            _ => {
                return Some(self.unsupported(pos, "an exception with a cause here. Use `ex-info`"))
            }
        };
        Some(emit::kernel("exception", vec![emit::text(class), message]))
    }

    fn branch(&mut self, args: &[Form], pos: Position) -> Expr {
        let (test, yes, no) = match args {
            [test, yes] => (test, yes, None),
            [test, yes, no] => (test, yes, Some(no)),
            _ => return self.usage("(if test then else)", pos),
        };
        let test = self.test(test);
        let yes = self.tail(yes);
        let no = no.map_or_else(emit::nil, |no| self.tail(no));
        emit::branch(test, yes, no)
    }

    fn binds(&mut self, args: &[Form], pos: Position) -> Expr {
        let Some((bindings, body)) = args.split_first() else {
            return self.usage("(let [name value] body)", pos);
        };
        let Some(pairs) = bindings.as_vector().filter(|items| items.len() % 2 == 0) else {
            return self.usage("(let [name value] body)", pos);
        };
        let reach = self.locals.len();
        let mut statements = Vec::new();
        for [pattern, value] in pairs.as_chunks::<2>().0 {
            let value = self.inner(value);
            self.bind(pattern, value, &mut statements);
        }
        let value = self.body(body, pos);
        self.locals.cut(reach);
        emit::block(statements, value)
    }

    /// `(loop [name value …] body)` is a function of its own, called with the
    /// first values. `recur` calls it again, which costs no stack.
    /// Implements [FLAVOR-CLOJURE-RECUR].
    fn repeats(&mut self, args: &[Form], pos: Position) -> Expr {
        let wanted = "(loop [name value] body)";
        let Some((bindings, body)) = args.split_first() else {
            return self.usage(wanted, pos);
        };
        let Some(pairs) = bindings.as_vector().filter(|items| items.len() % 2 == 0) else {
            return self.usage(wanted, pos);
        };
        let reach = self.locals.len();
        let mut statements = Vec::new();
        let mut firsts = Vec::new();
        let mut patterns = Vec::new();
        for (index, [pattern, value]) in pairs.as_chunks::<2>().0.iter().enumerate() {
            let value = self.inner(value);
            let first = self.names.fresh("_first");
            statements.push(emit::binding(&first, value, pattern.pos));
            let later = pairs.get(index * 2 + 2..).unwrap_or_default();
            if functions::mentions(later, pattern) {
                self.bind(pattern, emit::name(&first), &mut statements);
            }
            firsts.push(emit::name(&first));
            patterns.push(pattern.clone());
        }
        self.locals.cut(reach);
        let label = emit::linked(self.home, &self.lifted_name("loop"));
        let body = Form::list(body.to_vec(), pos);
        let captures = self.captured(&[&body]);
        let arity = functions::Arity {
            parameters: patterns,
            rest: None,
            body: match body.shape {
                Shape::List(items) => items,
                _ => Vec::new(),
            },
            pos,
        };
        let lifted = self.lower_body(&label, &label, &captures, &arity, None);
        self.statements.push(lifted);
        let mut all: Vec<_> = captures
            .held()
            .iter()
            .map(|name| emit::name(name))
            .collect();
        all.extend(firsts);
        emit::block(statements, Expr::call(emit::name(&label), all))
    }

    fn again(&mut self, args: &[Form], pos: Position) -> Expr {
        let Some(Recur {
            function,
            captures,
            takes,
        }) = self.recur.clone()
        else {
            return self.refuse(pos, "`recur` is not the last thing its `loop` or function does. Move it to the end of a branch, or call the function by its name.");
        };
        if args.len() != takes {
            return self.refuse(
                pos,
                format!("`recur` passes {} values, but its `loop` or function takes {takes}. Pass that many.", args.len()),
            );
        }
        let mut all: Vec<_> = captures.iter().map(|name| emit::name(name)).collect();
        all.extend(self.inners(args));
        Expr::call(emit::name(&function), all)
    }

    /// `try`: the body runs in a handler that answers with the fault, and what
    /// catches it runs after the handler is gone, so a `throw` there leaves the
    /// `try`. Implements [FLAVOR-CLOJURE-ERRORS].
    fn attempt(&mut self, args: &[Form], pos: Position) -> Expr {
        let head = |form: &Form| match &form.shape {
            Shape::List(items) => items.first().and_then(Form::as_symbol).map(str::to_owned),
            _ => None,
        };
        let is_clause = |form: &&Form| matches!(head(form).as_deref(), Some("catch" | "finally"));
        let body: Vec<_> = args
            .iter()
            .take_while(|form| !is_clause(form))
            .cloned()
            .collect();
        let recur = self.recur.take();
        let work = self.body(&body, pos);
        let why = self.names.fresh("_why");
        let mut catches = Vec::new();
        let mut cleanup = None;
        for clause in args.iter().skip(body.len()) {
            match (&clause.shape, head(clause).as_deref()) {
                (Shape::List(items), Some("catch")) if cleanup.is_none() => {
                    catches.extend(self.catches(items, &why, clause.pos));
                }
                (Shape::List(items), Some("finally")) if cleanup.is_none() => {
                    cleanup = Some(self.body(items.get(1..).unwrap_or_default(), clause.pos));
                }
                _ => {
                    self.report_usage(
                        "(try body (catch Exception e handler) (finally cleanup))",
                        clause.pos,
                    );
                }
            }
        }
        self.recur = recur;
        let tried = if catches.is_empty() {
            work
        } else {
            self.rescued(work, &why, catches, pos)
        };
        match cleanup {
            None => tried,
            Some(cleanup) => {
                let outcome = self.names.fresh("_caught");
                let statements = vec![
                    emit::binding(&outcome, caught(tried, pos), pos),
                    emit::binding("_", cleanup, pos),
                ];
                let result = emit::kernel("unlessFault", vec![emit::name(&outcome)]);
                emit::block(statements, result)
            }
        }
    }

    /// What `work` answers, or the handler of the first class its fault is one of.
    fn rescued(
        &mut self,
        work: Expr,
        why: &str,
        catches: Vec<(&'static str, Expr)>,
        pos: Position,
    ) -> Expr {
        let held = self.names.fresh("_caught");
        let result = || emit::name(&held);
        let rescue = catches.into_iter().rev().fold(
            emit::kernel("throwIt", vec![emit::name(why)]),
            |otherwise, (class, handler)| {
                if class.is_empty() {
                    return handler;
                }
                let is = emit::kernel(&format!("is{class}"), vec![emit::name(why)]);
                emit::branch(is, handler, otherwise)
            },
        );
        let fault = emit::binding(why, emit::kernel("faultOf", vec![result()]), pos);
        let chosen = emit::branch(
            emit::kernel("isFault", vec![result()]),
            emit::block(vec![fault], rescue),
            result(),
        );
        emit::block(vec![emit::binding(&held, caught(work, pos), pos)], chosen)
    }

    fn catches(
        &mut self,
        items: &[Form],
        why: &str,
        pos: Position,
    ) -> Option<(&'static str, Expr)> {
        let [_, kind, name, body @ ..] = items else {
            self.report_usage("(catch Exception e handler)", pos);
            return None;
        };
        let (Some(kind_name), Some(name)) = (kind.as_symbol(), name.as_symbol()) else {
            self.report_usage("(catch Exception e handler)", pos);
            return None;
        };
        let Some(class) = class(kind_name) else {
            self.report_unsupported(kind.pos, &format!("catching `{kind_name}`"));
            return None;
        };
        // A `catch` has to name the exception, used or not.
        if !functions::uses(body, name) {
            return Some((class, self.body(body, pos)));
        }
        let reach = self.locals.len();
        let held = self.add_local(name);
        let body = self.body(body, pos);
        self.locals.cut(reach);
        let named = emit::binding(&held, emit::name(why), pos);
        Some((class, emit::block(vec![named], body)))
    }
}

/// `work` as a value: what it answers, or the fault that stopped it.
fn caught(work: Expr, pos: Position) -> Expr {
    emit::kernel("caught", vec![emit::delayed("_start", work, pos)])
}
