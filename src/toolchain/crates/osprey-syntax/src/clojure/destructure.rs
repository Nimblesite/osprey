//! Taking a value apart where it is bound: `[a b & more :as all]` and
//! `{:keys [a b] :or {a 1} :as m, c :c}`.
//! Implements [FLAVOR-CLOJURE-DESTRUCTURING].
use super::emit;
use super::form::{Form, Shape};
use super::lower::{quoted, Lowerer};
use osprey_ast::{Expr, Position, Stmt};

impl Lowerer<'_> {
    /// Binds the names of `pattern` to the parts of `value`.
    pub(super) fn bind(&mut self, pattern: &Form, value: Expr, out: &mut Vec<Stmt>) {
        match &pattern.shape {
            Shape::Symbol(name) if name.contains('/') || name == "&" => {
                self.report(pattern.pos, crate::unreadable_near(name));
            }
            Shape::Symbol(name) if name == "_" => {
                out.push(emit::binding("_", value, pattern.pos));
            }
            Shape::Symbol(name) => {
                let held = self.add_local(name);
                out.push(emit::binding(&held, value, pattern.pos));
            }
            Shape::Vector(items) => {
                let held = self.hold(value, pattern, out);
                self.bind_items(items, &held, out);
            }
            Shape::Map(items) => {
                let held = self.hold(value, pattern, out);
                self.bind_keys(items, &held, pattern.pos, out);
            }
            Shape::Refused => {}
            _ => {
                self.report(pattern.pos, "This is not a name. Bind a name, a `[…]` of names, or a map such as `{:keys […]}`.");
            }
        }
    }

    fn hold(&mut self, value: Expr, pattern: &Form, out: &mut Vec<Stmt>) -> String {
        let held = self.names.fresh("_whole");
        out.push(emit::binding(&held, value, pattern.pos));
        held
    }

    fn bind_items(&mut self, items: &[Form], held: &str, out: &mut Vec<Stmt>) {
        let mut index = 0;
        let mut rest = items;
        while let Some((item, after)) = rest.split_first() {
            let place = Expr::Integer(index);
            match (&item.shape, after) {
                (Shape::Symbol(name), [more, after @ ..]) if name == "&" => {
                    let value = emit::kernel("restAfter", vec![emit::name(held), place]);
                    self.bind(more, value, out);
                    rest = after;
                }
                (Shape::Keyword(name), [all, after @ ..]) if name == "as" => {
                    self.bind(all, emit::name(held), out);
                    rest = after;
                }
                _ => {
                    let value = emit::kernel("nthOr", vec![emit::name(held), place, emit::nil()]);
                    self.bind(item, value, out);
                    index += 1;
                    rest = after;
                }
            }
        }
    }

    fn bind_keys(&mut self, items: &[Form], outer: &str, pos: Position, out: &mut Vec<Stmt>) {
        let held = self.names.fresh("_map");
        let table = emit::kernel("asTable", vec![emit::name(outer)]);
        out.push(emit::binding(&held, table, pos));
        let pairs = items.as_chunks::<2>().0;
        let defaults = pairs.iter().find_map(|[key, value]| match &value.shape {
            Shape::Map(items) if key.shape == Shape::Keyword("or".into()) => Some(items.clone()),
            _ => None,
        });
        let defaults = defaults.unwrap_or_default();
        for [key, value] in pairs {
            match &key.shape {
                Shape::Keyword(name) if name == "or" => {}
                Shape::Keyword(name) if name == "as" => {
                    self.bind(value, emit::name(&held), out);
                }
                Shape::Keyword(name) if ["keys", "strs", "syms"].contains(&name.as_str()) => {
                    self.bind_named(name, value, &held, &defaults, out);
                }
                Shape::Keyword(_) => {
                    self.report_unsupported(key.pos, "this key in a map of names");
                }
                _ => {
                    let read = self.inner(value);
                    self.bind_key(key, read, &held, &defaults, out);
                }
            }
        }
    }

    /// `:keys [a b]` binds `a` to the value of `:a` and `b` to that of `:b`.
    fn bind_named(
        &mut self,
        kind: &str,
        names: &Form,
        held: &str,
        defaults: &[Form],
        out: &mut Vec<Stmt>,
    ) {
        let Some(names) = names.as_vector() else {
            self.report_usage("{:keys [name name]}", names.pos);
            return;
        };
        for name in names {
            let (Shape::Symbol(text) | Shape::Keyword(text)) = &name.shape else {
                self.report_usage("{:keys [name name]}", name.pos);
                continue;
            };
            let key = Form::new(
                match kind {
                    "keys" => Shape::Keyword(text.clone()),
                    "strs" => Shape::Text(text.clone()),
                    _ => Shape::Symbol(text.clone()),
                },
                name.pos,
            );
            let own = text.rsplit('/').next().unwrap_or(text);
            let pattern = Form::symbol(own, name.pos);
            self.bind_key(&pattern, quoted(&key), held, defaults, out);
        }
    }

    fn bind_key(
        &mut self,
        pattern: &Form,
        key: Expr,
        held: &str,
        defaults: &[Form],
        out: &mut Vec<Stmt>,
    ) {
        let default = defaults
            .as_chunks::<2>()
            .0
            .iter()
            .find_map(|[name, value]| (name.shape == pattern.shape).then(|| value.clone()));
        let value = match default {
            None => emit::kernel("getOr", vec![emit::name(held), key, emit::nil()]),
            Some(default) => {
                let name = self.names.fresh("_key");
                out.push(emit::binding(&name, key, pattern.pos));
                let has = emit::kernel("hasEntry", vec![emit::name(held), emit::name(&name)]);
                let found = emit::kernel(
                    "getOr",
                    vec![emit::name(held), emit::name(&name), emit::nil()],
                );
                let default = self.inner(&default);
                emit::branch(has, found, default)
            }
        };
        self.bind(pattern, value, out);
    }
}
