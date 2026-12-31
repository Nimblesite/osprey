//! What the methods of Dart's own collections change, keep and answer
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_calls::Calls;
use super::alias_imports::Given;
use super::alias_literals::Runs;
use super::alias_operands::Receiver;
use super::alias_resizes::{made_as, resizes};
use super::alias_scan::{Point, Scan};
use super::alias_things::{Objs, Part};
use super::alias_told::Place;
use super::alias_types::{Value, COPIES, ITEM_OF, VIEWS};
use super::ast::{DartArg, DartExpr};
use super::collection_ops::is_mutator;
use super::collection_writes::named;

/// Methods that take an item out of their receiver.
const TAKES: [&str; 3] = ["remove", "removeAt", "removeLast"];

/// The methods that call a function literal once at most.
const ONCE: [&str; 2] = ["putIfAbsent", "update"];

impl<'p> Scan<'p> {
    /// `List.filled(…)`, `Map.of(…)` and the other constructors of the library's
    /// collections; `None` for any other call.
    pub(super) fn library_made(
        &mut self,
        node: &'p DartExpr,
        target: &'p DartExpr,
        name: &str,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> Option<Objs> {
        let kind = named(target).filter(|kind| !self.is_local(kind, at))?;
        if kind == "Future" && matches!(name, "value" | "sync") {
            return Some(self.given(Objs::new(), args, at).at(0));
        }
        if !matches!(
            kind,
            "List" | "Set" | "Map" | "Iterable" | "HashMap" | "LinkedHashMap"
        ) {
            return None;
        }
        self.type_callbacks(target, name, args);
        let site = self.runs(node, at);
        let made = self.collection(site, made_as(kind, name, args));
        let into = Objs::from([made]);
        let plain = |_: usize, count: usize, _: &[_]| vec![Objs::new(); count];
        let calls = Calls {
            gives: &plain,
            runs: Runs::Often,
        };
        let given = self.given_to(None, Objs::new(), args, Some(calls), at);
        self.made_with(&into, name, &given, at);
        self.reads_later(&into, (target, name, args), at);
        Some(into)
    }

    /// Puts in the new collection `into` what its constructor `name` was `given`.
    fn made_with(&mut self, into: &Objs, name: &str, given: &Given, at: &mut Point) {
        let items = match name {
            "filled" => given.at(1),
            "generate" => at.heap.read(&mut self.things, &given.at(1), &Part::Answer),
            _ => self.items(&given.all(), at),
        };
        self.put_items(into, &items, at);
        if name == "filled" {
            self.put_items(into, &items, at);
        }
    }

    /// The method `name` of `place`, which `target` spells, as far as it is one
    /// of a collection. Answers what it does, and the arguments.
    pub(super) fn library_called(
        &mut self,
        node: &'p DartExpr,
        (target, place): (&'p DartExpr, &Place),
        name: &'p str,
        args: &'p [DartArg],
        at: &mut Point,
    ) -> (Objs, Given) {
        let pos = self.near;
        let _site = self.runs(node, at);
        let items = self.items(&place.objs, at);
        let own = self.own_copy(node, name, &items, at);
        let items_of = |index: usize, count: usize, before: &[Objs]| {
            let mut held = vec![items.clone(); count];
            let first = match (name, index) {
                ("fold", 1) => before.first().cloned(),
                ("update", 1) => Some(own.clone()),
                _ => None,
            };
            if let (Some(first), Some(slot)) = (first, held.first_mut()) {
                *slot = first;
            }
            held
        };
        let library = matches!(self.value_of(target), Value::Collection) || is_library(name);
        if library {
            self.type_callbacks(target, name, args);
        }
        let known = library.then_some(Calls {
            gives: &items_of,
            runs: runs_of(name),
        });
        let receiver = Receiver {
            spelled: target,
            place,
            changes: is_mutator(name),
        };
        let given = self.walked((target, name, args), &place.objs, at, |this, at| {
            this.given_to_library(receiver, (name, args), known, at)
        });
        self.near = pos;
        self.changed_there((name, args), place, target, at);
        let answer = self.library_answer(node, place, name, &given, at);
        self.reads_later(&answer, (target, name, args), at);
        (answer, given)
    }

    /// What the method `name` of `target`, which was called just now, changes there.
    fn changed_there(
        &mut self,
        (name, args): (&str, &[DartArg]),
        place: &Place,
        target: &DartExpr,
        at: &mut Point,
    ) {
        if is_mutator(name) {
            self.written(place, target, self.near, at);
        }
        if resizes(name, args) {
            self.resized_there(place, target, self.near, at);
        } else if is_mutator(name) {
            let index = args.first().filter(|_| name == "update");
            let index = index.map(|index| &index.value);
            self.reset_there(place, (target, index), self.near, at);
        }
    }

    /// What `update` gives its function: the item, which nothing else holds
    /// until the function's answer goes where it was.
    fn own_copy(&mut self, node: &DartExpr, name: &str, items: &Objs, at: &mut Point) -> Objs {
        if name != "update" || items.is_empty() {
            return Objs::new();
        }
        let inner = self.items(items, at);
        let site = self.things.site(node);
        let own = Objs::from([self.make(site, 1, false)]);
        self.put_items(&own, &inner, at);
        own
    }

    fn library_answer(
        &mut self,
        node: &DartExpr,
        place: &Place,
        name: &str,
        given: &Given,
        at: &mut Point,
    ) -> Objs {
        let of = &place.objs;
        let answer = |this: &mut Self, index: usize, at: &mut Point| {
            let mut may = this.items(&place.objs, at);
            if name == "fold" {
                may.extend(given.at(0));
            }
            this.answered_by(&given.at(index), &may, at)
        };
        match name {
            "add" => self.put_items(of, &given.at(0), at),
            "insert" => self.put_items(of, &given.at(1), at),
            "fillRange" => {
                self.put_items(of, &given.at(2), at);
                self.put_items(of, &given.at(2), at);
            }
            "addAll" | "addEntries" | "insertAll" | "setAll" | "setRange" | "replaceRange" => {
                let items = self.items(&given.all(), at);
                self.put_items(of, &items, at);
            }
            "putIfAbsent" | "update" => {
                let mut made = answer(self, 1, at);
                let absent = given.args.iter().filter(|(label, _)| label.is_some());
                let absent: Objs = absent.flat_map(|(_, objs)| objs).copied().collect();
                made.extend(at.heap.read(&mut self.things, &absent, &Part::Answer));
                self.put_items(of, &made, at);
                return match name {
                    "update" => made,
                    _ => self.items(of, at),
                };
            }
            "updateAll" => {
                let made = answer(self, 0, at);
                self.put_items(of, &made, at);
            }
            "fold" => {
                let mut held = given.at(0);
                held.extend(answer(self, 1, at));
                return held;
            }
            "map" | "expand" => {
                let mut made = answer(self, 0, at);
                if name == "expand" {
                    made = self.items(&made, at);
                }
                return self.view(node, &[of], Some(&made), at);
            }
            "followedBy" => return self.view(node, &[of, &given.at(0)], None, at),
            _ if VIEWS.contains(&name) => return self.view(node, &[of], None, at),
            _ if COPIES.contains(&name) => {
                let mut items = self.items(of, at);
                items.extend(self.items(&given.at(0), at));
                let made = Objs::from([self.new_at(node, false)]);
                self.put_items(&made, &items, at);
                return made;
            }
            _ if TAKES.contains(&name) => return self.taken(node, place, at),
            "then" => {
                let mut held = answer(self, 0, at);
                held.extend(answer(self, 1, at));
                return held;
            }
            _ if ITEM_OF.contains(&name) => {
                let mut items = self.items(of, at);
                let absent = given.args.iter().filter(|(label, _)| label.is_some());
                let absent: Objs = absent.flat_map(|(_, objs)| objs).copied().collect();
                items.extend(at.heap.read(&mut self.things, &absent, &Part::Answer));
                return items;
            }
            _ if is_library(name) || self.is_plain(node) => {}
            _ => return Objs::from([self.new_at(node, true)]),
        }
        Objs::new()
    }

    fn is_plain(&self, node: &DartExpr) -> bool {
        self.value_of(node) == Value::Plain
    }

    /// The thing the call `node`, which is running, makes.
    fn new_at(&mut self, node: &DartExpr, open: bool) -> usize {
        let site = self.things.site(node);
        self.make(site, 0, open)
    }

    /// The item a call takes out of `place`. Nothing holds it from then on,
    /// unless something else does now.
    fn taken(&mut self, node: &DartExpr, place: &Place, at: &mut Point) -> Objs {
        let items = self.items(&place.objs, at);
        if items.is_empty() {
            return Objs::new();
        }
        let held = |held: &Objs| !held.is_disjoint(&items);
        let named = at.heap.names.values().any(held);
        let mut cells = at.heap.cells.iter();
        let kept = cells.any(|((of, _), held)| {
            !place.objs.contains(*of) && held.keys().any(|obj| items.contains(*obj))
        });
        if named || kept {
            return items;
        }
        let inner = self.items(&items, at);
        let taken = Objs::from([self.new_at(node, false)]);
        self.put_items(&taken, &inner, at);
        taken
    }
}

/// Whether some collection has a method `name` that this module knows.
fn is_library(name: &str) -> bool {
    is_mutator(name)
        || ITEM_OF.contains(&name)
        || COPIES.contains(&name)
        || VIEWS.contains(&name)
        || matches!(
            name,
            "fold" | "forEach" | "any" | "every" | "contains" | "join" | "indexWhere"
        )
}

fn runs_of(name: &str) -> Runs {
    if ONCE.contains(&name) {
        Runs::Once
    } else {
        Runs::Often
    }
}
