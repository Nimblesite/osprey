//! The things a Dart scan tells apart ([FLAVOR-DART-COLLECTION-ALIASES]). A
//! `Thing` stands for the objects one expression makes, for what a caller
//! gives, or for a part of another thing.
use super::alias_followed::{is_in, Fields};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// A thing, by its place in `Things`.
pub(super) type Obj = usize;
pub(super) type Objs = BTreeSet<Obj>;
/// What a part of a thing holds, and whether it holds it more than once.
pub(super) type Held = BTreeMap<Obj, bool>;

/// Parts of parts deeper than this are not told apart by what they are in.
pub(super) const DEEPEST: usize = 2;

/// A parameter, as a call gives it its argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Slot {
    /// What an extension's method is called on.
    Receiver,
    At(usize),
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Part {
    /// An item of a collection, or a value of a record.
    Item,
    /// The collection a lazy one reads its items from.
    Source,
    /// What a function that is over left its function literal.
    Captured,
    /// What calling a function answers.
    Answer,
    Field(Rc<str>),
}

impl Part {
    pub(super) fn field(name: &str) -> Self {
        Self::Field(name.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Thing {
    /// Holds the top-level variables and the static fields.
    World,
    This,
    /// What the caller of a function gives one of its parameters. The function
    /// is a literal's site, or 0 for one a class or a file declares.
    Param(usize, Slot),
    Part(Obj, Part),
    /// What the parts of this thing that are deeper than `DEEPEST` are in.
    Inside(Obj),
    Made(Made),
}

/// What the expression at `site` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Made {
    pub(super) site: usize,
    /// Which one, for a call that makes several.
    pub(super) nth: usize,
    /// All it made before the last time it ran.
    pub(super) older: bool,
    /// Whether it may hold things the scan did not see it given.
    pub(super) open: bool,
    /// Whether it is a function literal.
    pub(super) function: bool,
}

/// A thing, and what is asked of it all the time.
#[derive(Debug)]
struct Met {
    thing: Thing,
    /// What it is a part of, or the thing itself.
    root: Obj,
    /// How many parts it is away from that.
    depth: usize,
    /// Whether the way to it goes through a field that is not followed.
    wild: bool,
}

/// Every thing the scan has met.
#[derive(Debug, Default)]
pub(super) struct Things {
    all: Vec<Met>,
    ids: HashMap<Thing, Obj>,
    sites: BTreeMap<usize, usize>,
    fields: Fields,
}

impl Things {
    pub(super) fn with(fields: Fields) -> Self {
        Self {
            fields,
            ..Self::default()
        }
    }

    pub(super) fn id(&mut self, thing: Thing) -> Obj {
        if let Some(id) = self.ids.get(&thing) {
            return *id;
        }
        let id = self.all.len();
        let above = |of: Obj| self.all.get(of).map(|met| (met.root, met.depth, met.wild));
        let (root, depth, wild) = match &thing {
            Thing::Part(of, part) => {
                let (root, depth, wild) = above(*of).unwrap_or_default();
                let wild = wild || self.is_unfollowed(part);
                (root, depth.saturating_add(1), wild)
            }
            Thing::Inside(of) => (
                *of,
                DEEPEST.saturating_sub(1),
                !self.fields.unfollowed.is_empty(),
            ),
            _ => (id, 0, false),
        };
        self.all.push(Met {
            thing: thing.clone(),
            root,
            depth,
            wild,
        });
        let _new = self.ids.insert(thing, id);
        id
    }

    pub(super) fn find(&self, thing: &Thing) -> Option<Obj> {
        self.ids.get(thing).copied()
    }

    pub(super) fn get(&self, obj: Obj) -> &Thing {
        self.all.get(obj).map_or(&Thing::World, |met| &met.thing)
    }

    /// The number of the syntax node `node`, the same one each time.
    pub(super) fn site<T>(&mut self, node: &T) -> usize {
        let next = self.sites.len().saturating_add(1);
        let address = std::ptr::from_ref(node).addr();
        *self.sites.entry(address).or_insert(next)
    }

    /// What `obj` is a part of, or `obj` itself.
    pub(super) fn root(&self, obj: Obj) -> &Thing {
        self.get(self.root_of(obj))
    }

    /// The same, as a thing.
    pub(super) fn root_of(&self, obj: Obj) -> Obj {
        self.all.get(obj).map_or(obj, |met| met.root)
    }

    /// Whether the way to `obj` goes through a field that is not followed.
    pub(super) fn is_wild(&self, obj: Obj) -> bool {
        self.all.get(obj).is_some_and(|met| met.wild)
    }

    /// Whether the function did not make it, so its caller may know it.
    pub(super) fn is_given(&self, obj: Obj) -> bool {
        !matches!(self.root(obj), Thing::Made(_))
    }

    /// Whether `obj` stands for one object, not for several.
    pub(super) fn is_single(&self, obj: Obj) -> bool {
        match self.get(obj) {
            Thing::Made(made) => !made.older,
            Thing::Part(of, Part::Field(_)) => self.is_single(*of),
            Thing::Part(..) | Thing::Inside(_) => false,
            Thing::World | Thing::This | Thing::Param(..) => true,
        }
    }

    /// Whether `obj` is what a field holds that never holds a collection.
    pub(super) fn is_object(&self, obj: Obj) -> bool {
        matches!(self.get(obj), Thing::Part(_, Part::Field(field)) if is_in(&self.fields.objects, field))
    }

    /// Whether what `part` holds is not followed.
    pub(super) fn is_unfollowed(&self, part: &Part) -> bool {
        matches!(part, Part::Field(field) if is_in(&self.fields.unfollowed, field))
    }

    fn depth(&self, obj: Obj) -> usize {
        self.all.get(obj).map_or(0, |met| met.depth)
    }

    /// The thing that has `part` for `of`: deep in another, one thing has it for
    /// all of them.
    pub(super) fn holder(&mut self, of: Obj, part: &Part) -> Obj {
        if matches!(part, Part::Field(_) | Part::Answer) && self.depth(of) >= DEEPEST {
            let root = self.root_of(of);
            return self.id(Thing::Inside(root));
        }
        of
    }

    /// What a part of `of` holds when nothing was seen to put a thing there.
    pub(super) fn unseen(&mut self, of: Obj, part: &Part) -> Option<Obj> {
        let open = match self.root(of) {
            Thing::Made(made) => made.open && *part != Part::Answer,
            _ => true,
        };
        let unknown = open || self.is_unfollowed(part) || self.is_wild(of);
        if !unknown || matches!(part, Part::Source | Part::Captured) {
            return None;
        }
        if matches!(self.get(of), Thing::Part(_, Part::Item)) && self.depth(of) > DEEPEST {
            return Some(of);
        }
        Some(self.id(Thing::Part(of, part.clone())))
    }

    /// Whether `obj` is another thing once `site` has run again: what `site`
    /// made last, or a part of that.
    pub(super) fn ages(&self, obj: Obj, site: usize) -> bool {
        matches!(self.root(obj), Thing::Made(made) if made.site == site && !made.older)
    }

    /// `obj` once `site` has run again.
    pub(super) fn aged(&mut self, obj: Obj, site: usize) -> Obj {
        if !self.ages(obj, site) {
            return obj;
        }
        match self.get(obj).clone() {
            Thing::Made(made) if made.site == site => self.id(Thing::Made(Made {
                older: true,
                ..made
            })),
            Thing::Part(of, part) => match self.aged(of, site) {
                same if same == of => obj,
                older => self.id(Thing::Part(older, part)),
            },
            Thing::Inside(of) => {
                let of = self.aged(of, site);
                self.id(Thing::Inside(of))
            }
            _ => obj,
        }
    }
}
