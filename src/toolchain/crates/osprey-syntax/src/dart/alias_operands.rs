//! What the operands of an expression answered is in use until the whole of it
//! has run ([FLAVOR-DART-COLLECTION-ALIASES]): `[xs, grow(xs)]` shows what
//! `grow` leaves in both places.
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs};
use super::alias_told::{Cell, Place};
use super::alias_types::Value;
use super::alias_values::nowhere;
use super::ast::DartExpr;
use super::operand_order::{names_of, writes_in_place};

/// Starts the name of what operands answered, which no program has.
const OPERANDS: &str = "(operands ";

/// What operands answered, waiting for the rest of their expression.
#[derive(Debug, Clone)]
pub(super) struct Waiting {
    /// Where the one operand it is for is read from again once later ones have
    /// run, which `operand_order` sees to.
    read_again: Option<Cell>,
    /// Whether what runs now does so when nothing waits for it any more.
    rests: bool,
}

/// What a method is called on.
#[derive(Clone, Copy)]
pub(super) struct Receiver<'r> {
    pub(super) spelled: &'r DartExpr,
    pub(super) place: &'r Place,
    /// Whether the method changes a collection in place.
    pub(super) changes: bool,
}

pub(super) fn is_operands(name: &str) -> bool {
    name.starts_with(OPERANDS)
}

fn numbered(number: usize) -> String {
    format!("{OPERANDS}{number})")
}

impl<'p> Scan<'p> {
    /// What `operand` answers, and what it names.
    pub(super) fn operand(&mut self, operand: &'p DartExpr, at: &mut Point) -> Place {
        match operand {
            DartExpr::Ident(_) | DartExpr::Field { .. } => {
                let place = self.place(operand, at);
                if self.value_of(operand) == Value::Plain {
                    return nowhere(Objs::new());
                }
                place
            }
            _ => nowhere(self.value(operand, at)),
        }
    }

    /// What each of `operands` answers.
    pub(super) fn operands(&mut self, operands: &[&'p DartExpr], at: &mut Point) -> Vec<Objs> {
        self.in_turn(operands, at, |this, operand, _, at| {
            this.operand(operand, at)
        })
    }

    /// Runs each of `operands`, which is given what those before it answered.
    /// What they answered waits for the rest.
    pub(super) fn in_turn(
        &mut self,
        operands: &[&'p DartExpr],
        at: &mut Point,
        mut run: impl FnMut(&mut Self, &'p DartExpr, &[Objs], &mut Point) -> Place,
    ) -> Vec<Objs> {
        let waiting = self.wait_after(None, &[], at);
        let mut answers = Vec::new();
        for (ran, operand) in (1..).zip(operands) {
            let rest = operands.get(ran..).unwrap_or(&[]);
            let place = self.before(rest.to_vec(), |this| run(this, operand, &answers, at));
            self.wait(operand, &place, rest, at);
            answers.push(place.objs);
        }
        self.wait_no_more(waiting, at);
        answers
    }

    /// `run`, which evaluates `rest` while what `operand` answered waits.
    pub(super) fn after<T>(
        &mut self,
        (operand, place): (&'p DartExpr, &Place),
        rest: &[&'p DartExpr],
        at: &mut Point,
        run: impl FnOnce(&mut Self, &mut Point) -> T,
    ) -> T {
        let receiver = Receiver {
            spelled: operand,
            place,
            changes: false,
        };
        let waiting = self.wait_after(Some(receiver), rest, at);
        let answer = run(self, at);
        self.wait_no_more(waiting, at);
        answer
    }

    /// `run`, one turn of a loop over `items` that puts its answers in `made`,
    /// which has those of the turns before. Each turn has another item, unless
    /// one is there twice.
    pub(super) fn after_turns<T>(
        &mut self,
        made: Obj,
        items: &Objs,
        at: &mut Point,
        run: impl FnOnce(&mut Self, &mut Point) -> T,
    ) -> T {
        let waiting = self.waiting.len();
        let mut before = self.items(&Objs::from([made]), at);
        let twice = |obj: &Obj| {
            let mut cells = at.heap.cells.iter();
            cells.any(|((of, _), held)| *of != made && held.get(*obj) == Some(&true))
        };
        before.retain(|obj| !items.contains(*obj) || twice(obj));
        self.wait_for(None, before, at);
        let answer = run(self, at);
        self.wait_no_more(waiting, at);
        answer
    }

    /// Makes what `operand` answered wait while `rest` runs.
    fn wait(&mut self, operand: &DartExpr, place: &Place, rest: &[&DartExpr], at: &mut Point) {
        if !rest.is_empty() {
            let again = !place.inside && self.is_read_again(operand, rest);
            self.wait_with(place, again, at);
        }
    }

    /// Makes what is in `place` wait. `again` says that `place` is read once
    /// more when the rest has run.
    fn wait_with(&mut self, place: &Place, again: bool, at: &mut Point) {
        if place.objs.is_empty() {
            return;
        }
        if place.cell != Cell::Nowhere && again {
            self.wait_for(Some(place.cell.clone()), place.objs.clone(), at);
        } else if let Some(last) = self.waiting.iter().rposition(|it| it.read_again.is_none()) {
            let held = at.heap.names.entry(numbered(last)).or_default();
            held.extend(&place.objs);
        }
    }

    /// Whether the change that something in `rest` makes to the collection
    /// `operand` names comes before `operand` is read.
    fn is_read_again(&self, operand: &DartExpr, rest: &[&DartExpr]) -> bool {
        names_of(operand).is_some_and(|names| {
            rest.iter().any(|later| writes_in_place(later, operand))
                || !names.iter().any(|name| self.rebound.contains(*name))
        })
    }

    /// Makes `receiver` wait for `args`, and answers how much waited before. A
    /// method that changes a collection reads it once its arguments have run.
    pub(super) fn wait_after(
        &mut self,
        receiver: Option<Receiver<'_>>,
        args: &[&DartExpr],
        at: &mut Point,
    ) -> usize {
        let waiting = self.waiting.len();
        self.wait_for(None, Objs::new(), at);
        match receiver {
            Some(it) if it.changes => self.wait_with(it.place, true, at),
            Some(it) => self.wait(it.spelled, it.place, args, at),
            None => {}
        }
        waiting
    }

    /// `run`, code that runs when what waits since `from` no longer does.
    pub(super) fn resting<T>(&mut self, from: usize, run: impl FnOnce(&mut Self) -> T) -> T {
        self.rest(from, true);
        let answer = run(self);
        self.rest(from, false);
        answer
    }

    fn rest(&mut self, from: usize, rests: bool) {
        for waiting in self.waiting.iter_mut().skip(from) {
            waiting.rests = rests;
        }
    }

    fn wait_for(&mut self, read_again: Option<Cell>, objs: Objs, at: &mut Point) {
        let name = numbered(self.waiting.len());
        self.waiting.push(Waiting {
            read_again,
            rests: false,
        });
        let _before = at.heap.names.insert(name, objs);
    }

    /// Drops all that waits but the first `waiting`.
    pub(super) fn wait_no_more(&mut self, waiting: usize, at: &mut Point) {
        for number in waiting..self.waiting.len() {
            let _done = at.heap.names.remove(&numbered(number));
        }
        self.waiting.truncate(waiting);
    }

    /// Whether `name` is of what operands answered that still wait.
    pub(super) fn waits(&self, name: &str) -> bool {
        let mut waiting = self.waiting.iter().enumerate();
        waiting.any(|(number, known)| !known.rests && numbered(number) == name)
    }

    /// Whether the operand `name` waits for is read from `cell` again.
    pub(super) fn is_read_from(&self, name: &str, cell: &Cell) -> bool {
        let mut waiting = self.waiting.iter().enumerate();
        waiting.any(|(number, known)| {
            known.read_again.as_ref() == Some(cell) && numbered(number) == name
        })
    }
}
