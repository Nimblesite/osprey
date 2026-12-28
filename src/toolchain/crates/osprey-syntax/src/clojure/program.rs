//! A Clojure file as an Osprey program: its functions, and one step for each
//! other top-level form, run in the order they are written.
//! Implements [FLAVOR-CLOJURE-TOP-LEVEL].
use super::emit;
use super::form::{Form, Shape};
use super::functions::{counts, Arity};
use super::lower::Lowerer;
use super::scope::{Arities, Global, Locals};
use osprey_ast::{Position, Stmt};

/// Libraries a file may `:require`. Their functions are bundled.
const LIBRARIES: [&str; 3] = ["clojure.string", "clojure.set", "clojure.core"];

impl Lowerer<'_> {
    pub(super) fn top_level(&mut self, form: &Form) {
        let Shape::List(items) = &form.shape else {
            return self.runs(form);
        };
        let Some((head, args)) = items.split_first() else {
            return;
        };
        match head.as_symbol() {
            Some("ns") => self.namespace(args, form.pos),
            Some("require") => self.requires(args),
            Some("def") => self.defines(args, form.pos),
            Some("defn" | "defn-") => self.defines_function(args, form.pos),
            Some("declare") => self.declares(args),
            Some("comment") => {}
            Some("do") => {
                for form in args {
                    self.top_level(form);
                }
            }
            _ => self.runs(form),
        }
    }

    fn namespace(&mut self, args: &[Form], pos: Position) {
        let Some((name, clauses)) = args
            .split_first()
            .and_then(|(name, rest)| Some((name.as_symbol()?, rest)))
        else {
            self.report_usage("(ns name)", pos);
            return;
        };
        name.clone_into(&mut self.space);
        for clause in clauses {
            match &clause.shape {
                Shape::Text(_) => {}
                Shape::List(items) => match items.split_first() {
                    Some((head, libraries)) if head.shape == Shape::Keyword("require".into()) => {
                        self.requires(libraries);
                    }
                    Some((head, options))
                        if head.shape == Shape::Keyword("refer-clojure".into()) =>
                    {
                        self.excludes(options, clause.pos);
                    }
                    Some((head, _)) if head.shape == Shape::Keyword("gen-class".into()) => {}
                    _ => {
                        self.report_unsupported(clause.pos, "this part of `ns`. Use `:require`");
                    }
                },
                _ => {
                    self.report_usage("(ns name (:require [library :as alias]))", clause.pos);
                }
            }
        }
    }

    /// `(:refer-clojure :exclude [names])`: Clojure's own function of such a name
    /// is reached as `clojure.core/name` alone.
    fn excludes(&mut self, options: &[Form], pos: Position) {
        match options {
            [exclude, names] if exclude.shape == Shape::Keyword("exclude".into()) => {
                let names = names.as_vector().unwrap_or_default().iter();
                for name in names.filter_map(Form::as_symbol) {
                    drop(self.referred.insert(name.to_owned(), String::new()));
                }
            }
            _ => self.report_usage("(:refer-clojure :exclude [name])", pos),
        }
    }

    fn requires(&mut self, libraries: &[Form]) {
        for library in libraries {
            let written = match &library.shape {
                Shape::List(items) => match items.as_slice() {
                    [quote, quoted] if quote.as_symbol() == Some("quote") => quoted,
                    _ => library,
                },
                _ => library,
            };
            let (name, options) = match &written.shape {
                Shape::Symbol(name) => (name.as_str(), &[][..]),
                Shape::Vector(items) => match items.split_first() {
                    Some((first, rest)) => (first.as_symbol().unwrap_or_default(), rest),
                    None => ("", &[][..]),
                },
                _ => ("", &[][..]),
            };
            if LIBRARIES.contains(&name) {
                self.names_of(name, options);
            } else {
                self.report_unsupported(written.pos, &format!("the library `{name}`"));
            }
        }
    }

    fn names_of(&mut self, library: &str, options: &[Form]) {
        for option in options.chunks(2) {
            match option {
                [key, name] if key.shape == Shape::Keyword("as".into()) => {
                    let alias = name.as_symbol().unwrap_or_default().to_owned();
                    drop(self.aliases.insert(alias, library.to_owned()));
                }
                [key, names] if key.shape == Shape::Keyword("refer".into()) => {
                    for name in names.as_vector().unwrap_or_default() {
                        let own = name.as_symbol().unwrap_or_default();
                        drop(
                            self.referred
                                .insert(own.to_owned(), format!("{library}/{own}")),
                        );
                    }
                }
                [other, ..] => {
                    self.report_unsupported(
                        other.pos,
                        "this option of `:require`. Use `:as` or `:refer`",
                    );
                }
                [] => {}
            }
        }
    }

    /// Whether `name` may be defined here. A second definition would change
    /// what the code before it calls.
    fn is_new(&mut self, name: &str, pos: Position) -> bool {
        let taken = matches!(
            self.globals.get(name),
            Some(Global::Value(_) | Global::Function(_))
        );
        if taken {
            self.report(
                pos,
                format!("`{name}` is defined twice in this file. Rename one of them."),
            );
        }
        !taken
    }

    fn defines(&mut self, args: &[Form], pos: Position) {
        let (name, value) = match args {
            [name, value] => (name, value),
            [name, doc, value] if matches!(doc.shape, Shape::Text(_)) => (name, value),
            _ => {
                self.report_usage("(def name value)", pos);
                return;
            }
        };
        let Some(own) = name.as_symbol() else {
            self.report_usage("(def name value)", pos);
            return;
        };
        if !self.is_new(own, name.pos) {
            return;
        }
        let held = self.step(own, value, name.pos);
        drop(self.globals.insert(own.to_owned(), Global::Value(held)));
    }

    fn runs(&mut self, form: &Form) {
        let own = self.names.fresh("_step");
        drop(self.step(&own, form, form.pos));
    }

    /// `let own = step(before, |_start| => value)`: nothing after a step that
    /// failed runs. The answer is the linkage name of `own`.
    fn step(&mut self, own: &str, value: &Form, pos: Position) -> String {
        let waiting = self
            .globals
            .iter()
            .filter(|(_, global)| matches!(global, Global::Declared))
            .map(|(name, _)| name.clone())
            .min();
        if let Some(name) = waiting {
            self.report(
                pos,
                format!("This runs before `{name}` is defined, which is only declared so far. Move it below the `defn`."),
            );
        }
        own.clone_into(&mut self.owner);
        let value = self.inner(value);
        let before = self.last_step.as_deref().map_or_else(emit::nil, emit::name);
        let step = emit::kernel("step", vec![before, emit::delayed("_start", value, pos)]);
        let held = emit::linked(self.home, own);
        self.statements.push(emit::binding(&held, step, pos));
        self.last_step = Some(held.clone());
        held
    }

    fn declares(&mut self, args: &[Form]) {
        for name in args {
            match name.as_symbol() {
                Some(own) => {
                    if !self.globals.contains_key(own) {
                        drop(self.globals.insert(own.to_owned(), Global::Declared));
                    }
                }
                None => {
                    self.report_usage("(declare name)", name.pos);
                }
            }
        }
    }

    fn defines_function(&mut self, args: &[Form], pos: Position) {
        let wanted = "(defn name [parameters] body)";
        let Some((name, rest)) = args.split_first() else {
            self.report_usage(wanted, pos);
            return;
        };
        let written: Vec<_> = rest
            .iter()
            .enumerate()
            .skip_while(|(index, form)| {
                *index < 2 && matches!(form.shape, Shape::Text(_) | Shape::Map(_))
            })
            .map(|(_, form)| form.clone())
            .collect();
        let (Some(own), Some(arities)) = (name.as_symbol(), Arity::read_all(&written, pos)) else {
            self.report_usage(wanted, pos);
            return;
        };
        if !self.is_new(own, name.pos) {
            return;
        }
        let (fixed, rest) = match counts(&arities) {
            Ok(counts) => counts,
            Err(message) => {
                self.report(pos, message);
                return;
            }
        };
        let shape = Arities {
            label: format!("{}/{own}", self.space),
            space: self.home.to_owned(),
            name: own.to_owned(),
            fixed,
            rest,
            captures: Vec::new(),
        };
        drop(self.globals.insert(own.to_owned(), Global::Function(shape)));
        self.lower_bodies(own, &arities);
    }

    /// A `defn` of the bundled library, whose name is known already.
    pub(super) fn library_function(&mut self, form: &Form) {
        let Shape::List(items) = &form.shape else {
            return;
        };
        if let [_, name, rest @ ..] = items.as_slice()
            && let (Some(own), Some(arities)) = (name.as_symbol(), Arity::read_all(rest, form.pos))
        {
            self.lower_bodies(own, &arities);
        }
    }

    fn lower_bodies(&mut self, own: &str, arities: &[Arity]) {
        for arity in arities {
            if arity.body.len() > 1
                && let Some(Form {
                    shape: Shape::Map(_),
                    pos,
                }) = arity.body.first()
            {
                self.report_unsupported(*pos, "`:pre` and `:post` conditions. Use `assert`");
            }
            let function = super::scope::body_name(self.home, own, &arity.suffix());
            let lowered = self.lower_body(&function, own, &Locals::default(), arity, None);
            self.statements.push(lowered);
        }
    }

    /// The checks that need the whole file, and the program's `main`.
    pub(super) fn finish(&mut self) {
        for (name, given, pos) in std::mem::take(&mut self.early_calls) {
            let takes = match self.globals.get(&name) {
                Some(Global::Function(arities)) => arities.fixed.contains(&given),
                _ => false,
            };
            if !takes {
                self.report(pos, format!("`{name}` is declared, and no `defn` below gives it a body that takes {given} arguments. Define it, or pass the number it takes."));
            }
        }
        let last = self.last_step.as_deref().map_or_else(emit::nil, emit::name);
        let body = emit::kernel("finish", vec![last]);
        let mut main = emit::function("main".into(), Vec::new(), body, None);
        if let Stmt::Function { return_type, .. } = &mut main {
            *return_type = None;
        }
        self.statements.push(main);
    }
}
