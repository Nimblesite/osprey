//! `clojure.core`, `clojure.string` and `clojure.set`, written in Clojure over
//! the runtime. Implements [FLAVOR-CLOJURE-LIBRARY].
use super::emit;
use super::form::{Form, Shape};
use super::functions::{counts, Arity};
use super::lower::Lowerer;
use super::scope::{Arities, Global};
use osprey_ast::Stmt;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const SOURCE: &str = include_str!("core.clj");

/// Names of Clojure's core that this flavor refuses by name.
/// Implements [FLAVOR-CLOJURE-REFUSED].
const REFUSED: &[&str] = &[
    "agent",
    "alter-var-root",
    "amap",
    "areduce",
    "atom",
    "await",
    "binding",
    "bound-fn",
    "commute",
    "compare-and-set!",
    "cycle",
    "defmacro",
    "defmethod",
    "defmulti",
    "defonce",
    "defprotocol",
    "defrecord",
    "defstruct",
    "deftype",
    "delay",
    "deliver",
    "dosync",
    "eval",
    "eduction",
    "extend",
    "extend-protocol",
    "extend-type",
    "force",
    "format",
    "future",
    "gen-class",
    "import",
    "in-ns",
    "instance?",
    "iterate",
    "iterator-seq",
    "lazy-cat",
    "lazy-seq",
    "letfn",
    "line-seq",
    "load-file",
    "load-string",
    "locking",
    "loop*",
    "macroexpand",
    "memoize",
    "meta",
    "monitor-enter",
    "pmap",
    "pr",
    "print",
    "printf",
    "promise",
    "proxy",
    "rand",
    "rand-int",
    "rand-nth",
    "rationalize",
    "re-find",
    "re-groups",
    "re-matcher",
    "re-matches",
    "re-pattern",
    "re-seq",
    "read-line",
    "read-string",
    "ref",
    "reify",
    "reset!",
    "satisfies?",
    "seque",
    "set!",
    "shuffle",
    "slurp",
    "sorted-map",
    "sorted-map-by",
    "sorted-set",
    "sorted-set-by",
    "spit",
    "swap!",
    "swap-vals!",
    "time",
    "trampoline",
    "transduce",
    "transient",
    "type",
    "use",
    "var",
    "vary-meta",
    "volatile!",
    "vswap!",
    "while",
    "with-meta",
    "with-open",
    "with-out-str",
];

/// One library function with everything lifted out of it.
#[derive(Debug)]
struct Part {
    statements: Vec<Stmt>,
    uses: BTreeSet<String>,
}

/// The lowered library.
#[derive(Debug, Default)]
pub(super) struct Library {
    functions: HashMap<String, Arities>,
    parts: BTreeMap<String, Part>,
}

/// Whether `name` is one of Clojure's that the flavor does not have.
pub(super) fn is_refused(name: &str) -> bool {
    REFUSED.contains(&name)
}

impl Library {
    pub(super) fn function(&self, name: &str) -> Option<&Arities> {
        self.functions
            .get(name)
            .filter(|_| !name.starts_with("osprey/") || INTERNAL.contains(&name))
    }

    /// Lowers the bundled source. Its functions may use each other in any order.
    pub(super) fn new() -> Self {
        let (forms, errors) = super::read(SOURCE);
        debug_assert!(errors.is_empty(), "bundled Clojure: {errors:?}");
        let mut lowerer = Lowerer::new(None, "clojure.core");
        let mut library = Self::default();
        for form in &forms {
            if let Some((name, shape)) = signature(form) {
                drop(library.functions.insert(name.clone(), shape.clone()));
                drop(lowerer.globals.insert(name, Global::Function(shape)));
            }
        }
        for form in &forms {
            library.add(form, &mut lowerer);
        }
        debug_assert!(
            lowerer.errors.is_empty(),
            "bundled Clojure: {:?}",
            lowerer.errors
        );
        library
    }

    fn add(&mut self, form: &Form, lowerer: &mut Lowerer<'_>) {
        let Some((name, shape)) = signature(form) else {
            return;
        };
        lowerer.uses.clear();
        lowerer.library_function(form);
        lowerer.statements.push(emit::function(
            shape.value_name(),
            Vec::new(),
            shape.closure(form.pos),
            None,
        ));
        let part = Part {
            statements: std::mem::take(&mut lowerer.statements),
            uses: std::mem::take(&mut lowerer.uses),
        };
        drop(self.parts.insert(name, part));
    }

    /// The functions `wanted` needs and no others.
    pub(super) fn functions_for(&self, wanted: &BTreeSet<String>) -> Vec<Stmt> {
        let mut kept = BTreeSet::new();
        let mut waiting: Vec<_> = wanted.iter().cloned().collect();
        while let Some(name) = waiting.pop() {
            if let Some(part) = self.parts.get(&name)
                && kept.insert(name)
            {
                waiting.extend(part.uses.iter().cloned());
            }
        }
        kept.iter()
            .filter_map(|name| self.parts.get(name))
            .flat_map(|part| part.statements.iter().cloned())
            .collect()
    }
}

/// Library functions no program names, which macros put in its place.
const INTERNAL: [&str; 2] = ["osprey/no-match", "osprey/fail-assert"];

/// A bundled `defn`'s name and the argument counts it takes.
fn signature(form: &Form) -> Option<(String, Arities)> {
    let Shape::List(items) = &form.shape else {
        return None;
    };
    let [_, name, rest @ ..] = items.as_slice() else {
        return None;
    };
    let name = name.as_symbol()?;
    let (fixed, rest) = counts(&Arity::read_all(rest, form.pos)?).ok()?;
    let label = if name.contains('/') && name.len() > 1 {
        name.to_owned()
    } else {
        format!("clojure.core/{name}")
    };
    let shape = Arities {
        label,
        space: super::BUNDLED_NAMESPACE.to_owned(),
        name: name.to_owned(),
        fixed,
        rest,
        captures: Vec::new(),
    };
    Some((name.to_owned(), shape))
}
