//! What other function literals changed, told where they may run
//! ([FLAVOR-DART-COLLECTION-ALIASES]): each change once per point, whichever of
//! them made it.
use super::alias_elsewhere::Away;
use super::alias_events::{Event, Written};
use super::alias_later::Later;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs};
use super::alias_told::{Act, By, Place};
use super::alias_wording::Missed;
use osprey_ast::Position;
use std::cell::OnceCell;
use std::rc::Rc;

/// What is known of a point while the changes that others make there are told.
#[derive(Default)]
pub(super) struct Telling {
    /// The literals that may still be called.
    pub(super) callable: OnceCell<Vec<usize>>,
    /// The names read later that hold what a function is given, and that.
    pub(super) given: OnceCell<Vec<(String, Objs)>>,
    pub(super) away: Away,
    /// What other literals change that was told, and who would not see it.
    again: Vec<Again>,
}

/// A change that others make, as it is told at one point.
struct Again {
    event: Rc<Event>,
    /// Who would not see it, once that was asked.
    missed: OnceCell<Option<Missed>>,
}

impl Telling {
    /// Which of the changes told `event` is like but for what makes it, and
    /// whether it is the first.
    fn again(&mut self, event: &Rc<Event>) -> (usize, bool) {
        let known = self.again.iter();
        if let Some(index) = known.clone().position(|known| known.event.is_like(event)) {
            return (index, false);
        }
        let index = known.count();
        self.again.push(Again {
            event: Rc::clone(event),
            missed: OnceCell::new(),
        });
        (index, true)
    }
}

impl Scan<'_> {
    /// The same for one that was seen at `places` when a function literal ran
    /// elsewhere, which it may do at `at`. The functions around may know it
    /// already, and it may be that nothing read `later` can miss it.
    pub(super) fn tell_again(
        &mut self,
        event: &Rc<Event>,
        places: &Written,
        is_known: bool,
        later: Option<&Later>,
        at: &Point,
    ) {
        if is_known && matches!(**event, Event::Apart(..)) {
            return;
        }
        let (like, is_first) = self.told_again(event);
        if !is_known && is_first {
            self.summarize_again(event, at);
        }
        if later.is_some_and(|later| self.may_miss(event, later)) {
            self.refuse_again(event, places, like, at);
        }
    }

    /// Tells the functions around of `event`, which another literal made.
    fn summarize_again(&mut self, event: &Event, at: &Point) {
        let Event::Change {
            obj,
            above,
            place,
            cause,
            declared,
            ..
        } = event
        else {
            self.happened(event.clone(), None);
            return;
        };
        let is_local = *declared == Some(usize::MAX);
        let (by, pos) = (cause.by(), Position::default());
        self.summarize(*obj, above, place, Act { by, pos }, is_local, at);
    }

    /// Those of `places` at which no change to `obj` is refused yet.
    fn untold(&self, obj: Obj, places: &Written) -> Vec<Position> {
        let places = places.iter();
        let places = places.map(|&(line, column)| Position { line, column });
        places.filter(|pos| !self.is_told(obj, *pos)).collect()
    }

    /// Refuses the change `event`, which was told as the one at `like`, at each
    /// of `places` if something read later would not see it.
    fn refuse_again(&mut self, event: &Rc<Event>, places: &Written, like: usize, at: &Point) {
        let Event::Change {
            obj, place, cause, ..
        } = &**event
        else {
            return;
        };
        let by = cause.by();
        let places = self.untold(*obj, places);
        let who = places
            .first()
            .and_then(|_| self.who_missed_again(like, by, at));
        if let Some(missed) = who {
            let _new = self.replays.refused.insert(Rc::clone(event));
            let acts = places.iter().map(|&pos| Act { by, pos });
            acts.for_each(|act| self.refuse_untold(&missed, *obj, place, act, at));
        }
    }

    /// Refuses the change unless that is told already.
    fn refuse_untold(
        &mut self,
        missed: &Missed,
        obj: Obj,
        place: &Place,
        act: Act<'_>,
        at: &Point,
    ) {
        if !self.is_told(obj, act.pos) {
            let _refused = self.refuse_missed(missed, obj, place, act, at);
        }
    }

    fn told_again(&mut self, event: &Rc<Event>) -> (usize, bool) {
        let telling = self.telling.get_or_insert_default();
        telling.again(event)
    }

    /// Who would not see the change that was told as the one at `like`, when
    /// this makes it. That is asked once, unless it depends on what makes it.
    fn who_missed_again(&mut self, like: usize, by: By<'_>, at: &Point) -> Option<Missed> {
        let known = self.telling.as_ref()?.again.get(like)?;
        let is_same = by.cache().is_none() && by.is_sure();
        if let Some(missed) = known.missed.get().filter(|_| is_same) {
            return missed.clone();
        }
        let missed = match &*Rc::clone(&known.event) {
            Event::Change {
                obj, above, place, ..
            } => self.who_missed(*obj, above, place, by, at),
            Event::Apart(..) => None,
        };
        if is_same {
            let known = self.telling.as_ref()?.again.get(like)?;
            let _set = known.missed.set(missed.clone());
        }
        missed
    }
}
