//! The things a Dart scan tells apart ([FLAVOR-DART-COLLECTION-ALIASES]). A
//! `Thing` stands for the objects one expression makes, for what a caller
//! gives, or for a part of another thing.
use super::alias_cells::Compared;
use super::alias_followed::{is_in, Fields};
use osprey_ast::fast_hash::FastMap;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A thing, by its place in `Things`.
pub(super) type Obj = usize;
pub(super) use super::alias_sets::{Held, Objs};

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

impl Slot {
    /// The name an argument for it is given with.
    pub(super) fn label(self) -> Option<String> {
        match self {
            Self::Named(name) => Some(name),
            Self::Receiver | Self::At(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Part {
    /// An item of a collection, or a value of a record.
    Item,
    /// The collection a lazy one reads its items from.
    Source,
    /// What the code of a lazy collection reads for each item.
    Reads,
    /// What a function that is over left its function literal.
    Captured,
    /// What calling a function answers.
    Answer,
    Field(Rc<str>),
}

impl Part {
    /// Whether what it holds is inside the thing it is a part of.
    pub(super) fn is_inside(&self) -> bool {
        matches!(
            self,
            Self::Item | Self::Source | Self::Reads | Self::Captured
        )
    }

    pub(super) fn field(name: &str) -> Self {
        Self::Field(name.into())
    }

    pub(super) fn name(&self) -> Option<String> {
        match self {
            Self::Field(field) => Some(field.to_string()),
            _ => None,
        }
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
    /// A variable or field by its name, for lazy code that reads it: one of the
    /// function with this number, or, with 0, any other.
    State(String, usize),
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
    pub(super) kind: Kind,
}

/// What counts for several things that are taken as one comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Kind {
    /// A collection that throws when it is changed.
    Fixed,
    /// A list that throws when it gets another length.
    Sized,
    /// A function literal.
    Function,
    Other,
}

impl Kind {
    pub(super) fn one_of(kinds: impl Iterator<Item = Self>) -> Self {
        kinds.min().unwrap_or(Self::Other)
    }
}

impl Made {
    pub(super) fn is_function(&self) -> bool {
        self.kind == Kind::Function
    }
}

/// What a part holds when nothing was seen to put a thing there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Unseen {
    Nothing,
    /// The thing it is a part of, which stands for its own parts.
    Whole,
    /// The part, as a thing.
    Part,
}

/// Bit flags on [`Met`].
const MET_WILD: u8 = 1;
const MET_UNSEEN: u8 = 2;
const MET_OBJECT: u8 = 4;
const MET_WILD_READ: u8 = 8;

/// A thing, and what is asked of it all the time.
#[derive(Debug)]
struct Met {
    thing: Thing,
    /// What it is a part of, or the thing itself.
    root: Obj,
    /// How many parts it is away from that.
    depth: usize,
    /// Interned ID of the field this thing was read from, if any.
    read_field: Option<u32>,
    /// Cached `Thing::Inside(self)` ID for roots, avoiding repeated hash lookups (#973).
    inside: Option<Obj>,
    /// Packed `MET_*` flags (`wild`, `unseen`, `object`, `wild_read`).
    flags: u8,
}

impl Met {
    const fn has(&self, flag: u8) -> bool {
        (self.flags & flag) != 0
    }
}

/// Every thing the scan has met.
#[derive(Debug, Default)]
pub(super) struct Things {
    /// The sites that made something anew, in the order they did.
    pub(super) anew: Vec<usize>,
    pub(super) compared: RefCell<Compared>,
    all: Vec<Met>,
    ids: FastMap<Thing, Obj>,
    /// What each site made the last time it ran, and the parts of that.
    fresh: FastMap<usize, Vec<Obj>>,
    sites: BTreeMap<usize, usize>,
    fields: Fields,
    /// Interned field names for fast `Meeting` comparisons (#973).
    field_ids: FastMap<Rc<str>, u32>,
    field_names: Vec<Rc<str>>,
    /// Function-kind `Made` objects indexed by their syntax site (#973).
    site_functions: FastMap<usize, Vec<Obj>>,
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
        let met = self.met(id, thing.clone());
        self.all.push(met);
        if let Thing::Inside(root) = &thing
            && let Some(entry) = self.all.get_mut(*root)
        {
            entry.inside = Some(id);
        } else if let Thing::Made(made) = &thing
            && made.is_function()
        {
            self.site_functions.entry(made.site).or_default().push(id);
        }
        let _new = self.ids.insert(thing, id);
        if let Some(site) = self.made_at(id) {
            self.fresh.entry(site).or_default().push(id);
        }
        id
    }

    /// Whether the program makes `obj`, and code elsewhere may put more in it.
    pub(super) fn is_open(&self, obj: Obj) -> bool {
        matches!(self.get(obj), Thing::Made(made) if made.open)
    }

    /// What is known of `thing`, which is new and gets `id`.
    fn met(&mut self, id: Obj, thing: Thing) -> Met {
        let place = match &thing {
            Thing::Part(of, part) => self.part_place(*of, part),
            Thing::Inside(of) => (
                *of,
                DEEPEST.saturating_sub(1),
                !self.fields.unfollowed.is_empty(),
            ),
            _ => (id, 0, false),
        };
        self.met_at(thing, place)
    }

    fn part_place(&self, of: Obj, part: &Part) -> (Obj, usize, bool) {
        let (root, depth, wild) = self
            .all
            .get(of)
            .map_or_else(Default::default, |m| (m.root, m.depth, m.has(MET_WILD)));
        (
            root,
            depth.saturating_add(1),
            wild || self.is_unfollowed(part),
        )
    }

    /// The same for one at `depth` in `root`, which may be `wild`.
    fn met_at(&mut self, thing: Thing, (root, depth, wild): (Obj, usize, bool)) -> Met {
        let flags = self.met_flags(&thing, wild);
        let read_field = self.read_field_of(&thing);
        Met {
            thing,
            root,
            depth,
            read_field,
            inside: None,
            flags,
        }
    }

    fn read_field_of(&mut self, thing: &Thing) -> Option<u32> {
        match thing {
            Thing::Part(_, Part::Field(field)) => Some(self.intern_field(field)),
            Thing::Part(of, _) => self.read_field_id(*of),
            _ => None,
        }
    }

    fn intern_field(&mut self, field: &Rc<str>) -> u32 {
        if let Some(&id) = self.field_ids.get(field.as_ref()) {
            return id;
        }
        let id = u32::try_from(self.field_names.len()).unwrap_or(u32::MAX);
        self.field_names.push(Rc::clone(field));
        let _new = self.field_ids.insert(Rc::clone(field), id);
        id
    }

    fn met_flags(&self, thing: &Thing, wild: bool) -> u8 {
        let unseen = matches!(thing, Thing::Part(of, part)
            if self.is_holder(*of, part) && self.unseen_in(*of, part) == Unseen::Part);
        let object = matches!(thing, Thing::Part(_, Part::Field(field))
            if is_in(&self.fields.objects, field));
        let wild_read = match thing {
            Thing::Part(of, Part::Field(_)) => self.is_wild(*of),
            Thing::Part(of, _) => self.is_wild_read(*of),
            _ => false,
        };
        (u8::from(wild) * MET_WILD)
            | (u8::from(unseen) * MET_UNSEEN)
            | (u8::from(object) * MET_OBJECT)
            | (u8::from(wild_read) * MET_WILD_READ)
    }

    /// The things that are older once `site` has run again.
    pub(super) fn fresh_at(&self, site: usize) -> &[Obj] {
        self.fresh.get(&site).map_or(&[], Vec::as_slice)
    }

    /// What `obj` is a part of, when it is what that part holds until something
    /// is put there.
    pub(super) fn unseen_part_of(&self, obj: Obj) -> Option<Obj> {
        let met = self.all.get(obj)?;
        match met.thing {
            Thing::Part(of, _) if met.has(MET_UNSEEN) => Some(of),
            _ => None,
        }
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
        self.all.get(obj).is_some_and(|met| met.has(MET_WILD))
    }

    /// Whether the function did not make it, so its caller may know it.
    pub(super) fn is_given(&self, obj: Obj) -> bool {
        !matches!(self.root(obj), Thing::Made(_) | Thing::State(_, 1..))
    }

    /// Whether `obj` stands for one object, not for several.
    pub(super) fn is_single(&self, obj: Obj) -> bool {
        match self.get(obj) {
            Thing::Made(made) => !made.older,
            Thing::Part(of, Part::Field(_)) => self.is_single(*of),
            Thing::Part(..) | Thing::Inside(_) => false,
            Thing::World | Thing::This | Thing::Param(..) | Thing::State(..) => true,
        }
    }

    /// Whether `obj` is what a field holds that never holds a collection.
    pub(super) fn is_object(&self, obj: Obj) -> bool {
        self.all.get(obj).is_some_and(|met| met.has(MET_OBJECT))
    }

    pub(super) fn is_wild_read(&self, obj: Obj) -> bool {
        self.all.get(obj).is_some_and(|met| met.has(MET_WILD_READ))
    }

    pub(super) fn read_field_id(&self, obj: Obj) -> Option<u32> {
        self.all.get(obj).and_then(|met| met.read_field)
    }

    pub(super) fn wild_field_id(&self, obj: Obj) -> Option<u32> {
        self.all
            .get(obj)
            .filter(|m| m.has(MET_WILD_READ))?
            .read_field
    }

    pub(super) fn field_id_of(&self, field: &str) -> Option<u32> {
        self.field_ids.get(field).copied()
    }

    pub(super) fn field_name(&self, id: u32) -> Option<&str> {
        self.field_names
            .get(usize::try_from(id).ok()?)
            .map(Rc::as_ref)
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
        if self.is_holder(of, part) {
            of
        } else {
            self.inside_of(of)
        }
    }

    /// Cached `Thing::Inside(root_of(of))` ID (#973).
    pub(super) fn inside_of(&mut self, of: Obj) -> Obj {
        let root = self.root_of(of);
        self.all
            .get(root)
            .and_then(|met| met.inside)
            .unwrap_or_else(|| self.id(Thing::Inside(root)))
    }

    /// All function-kind `Made` objects created for `site` (#973).
    pub(super) fn functions_at_site(&self, site: usize) -> &[Obj] {
        self.site_functions.get(&site).map_or(&[], Vec::as_slice)
    }

    /// Whether `of` has `part` itself, as `holder` answers.
    pub(super) fn is_holder(&self, of: Obj, part: &Part) -> bool {
        !matches!(part, Part::Field(_) | Part::Answer) || self.depth(of) < DEEPEST
    }

    /// What a part of `of` holds when nothing was seen to put a thing there.
    pub(super) fn unseen(&mut self, of: Obj, part: &Part) -> Option<Obj> {
        match self.unseen_in(of, part) {
            Unseen::Nothing => None,
            Unseen::Whole => Some(of),
            Unseen::Part => Some(self.id(Thing::Part(of, part.clone()))),
        }
    }

    /// The same, for whoever knows the part of `of` as a thing.
    pub(super) fn unseen_in(&self, of: Obj, part: &Part) -> Unseen {
        let open = match self.root(of) {
            Thing::Made(made) => made.open && *part != Part::Answer,
            _ => true,
        };
        let unknown = open || self.is_unfollowed(part) || self.is_wild(of);
        if !unknown || matches!(part, Part::Source | Part::Reads | Part::Captured) {
            return Unseen::Nothing;
        }
        if matches!(self.get(of), Thing::Part(_, Part::Item)) && self.depth(of) > DEEPEST {
            return Unseen::Whole;
        }
        Unseen::Part
    }

    /// Whether `obj` is another thing once `site` has run again: what `site`
    /// made last, or a part of that.
    pub(super) fn ages(&self, obj: Obj, site: usize) -> bool {
        matches!(self.root(obj), Thing::Made(made) if made.site == site && !made.older)
    }

    /// The site that made `obj`, or what it is a part of, the last time it ran.
    pub(super) fn made_at(&self, obj: Obj) -> Option<usize> {
        match self.root(obj) {
            Thing::Made(made) if !made.older => Some(made.site),
            _ => None,
        }
    }

    /// The site that made `obj`, or what it is a part of, at any time.
    pub(super) fn made_at_any(&self, obj: Obj) -> Option<usize> {
        match self.root(obj) {
            Thing::Made(made) => Some(made.site),
            _ => None,
        }
    }

    /// The site of the function literal that `obj` is, if it is one.
    pub(super) fn function_site(&self, obj: Obj) -> Option<usize> {
        match self.get(obj) {
            Thing::Made(made) if made.is_function() => Some(made.site),
            _ => None,
        }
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
