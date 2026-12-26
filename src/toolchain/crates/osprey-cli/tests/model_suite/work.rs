//! Random work that faults, aborts, asks a handler or never ends, inside `try`,
//! `handle`, `finally` and timed fibers, and the Osprey program that does it.
use crate::dice::Dice;
use crate::integers::Fault;
use std::fmt::Write as _;

/// What each piece answers is a text. A piece with a `when` acts only in the
/// run whose number is `when`, and answers a plain text in the others.
pub(crate) enum Work {
    /// Notes its mark in the trail.
    Say(usize),
    Fail(Fault, usize),
    /// Performs the abort operation of one of two effects.
    Leave(usize, usize),
    /// Performs a value operation; the arm of the nearest `Answer` answers.
    Ask,
    /// Loops until a deadline ends it.
    Stay(usize),
    Both(Box<Work>, Box<Work>),
    /// `try { body } finally { last }`, its `Result` written out.
    Try(Box<Work>, Last),
    /// `handle Leave { arm }` around the body.
    Catch(usize, Box<Work>, Box<Work>, Last),
    /// `handle Ask { arm }` around the body.
    Answer(Box<Work>, Box<Work>, Last),
    Suspend(Box<Suspend>),
    /// A fiber with a deadline that only `Stay` misses.
    Timed(Box<Work>),
}

/// What a `finally` does, when there is one.
pub(crate) type Last = Option<Box<Work>>;

/// A `control once` operation performed in the middle of a `try`, whose arm
/// works before and after it lets the body go on.
pub(crate) struct Suspend {
    pub(crate) before: Work,
    pub(crate) after: Work,
    pub(crate) last: Last,
    /// What the body does after its `try`.
    pub(crate) tail: Work,
    pub(crate) arm_first: Work,
    /// Whether the arm holds a `try` around `resume`.
    pub(crate) guarded: bool,
    pub(crate) arm_last: Work,
    pub(crate) outer_last: Last,
}

/// What a place may do, one bit each: the exits something answers for, and more.
const LEAVES_FIRST: u8 = 1;
const LEAVES_SECOND: u8 = 2;
const FAILS: u8 = 4;
const ASKS: u8 = 8;
const STAYS: u8 = 16;
const SUSPENDS: u8 = 32;

#[derive(Clone, Copy)]
pub(crate) struct Place(u8);

impl Place {
    /// A `finally`, or a fiber of its own: nothing may leave it.
    const CLOSED: Self = Self(0);

    const fn has(self, right: u8) -> bool {
        self.0 & right != 0
    }

    const fn with(self, right: u8) -> Self {
        Self(self.0 | right)
    }

    const fn without(self, rights: u8) -> Self {
        Self(self.0 & !rights)
    }

    /// An arm runs outside its `handle` and must end.
    const fn arm(self) -> Self {
        self.without(STAYS | SUSPENDS)
    }
}

const RUNS: usize = 4;
pub(crate) const RUN_NUMBERS: [usize; RUNS] = [0, 1, 2, 3];
const FAULTS: &[Fault] = &[Fault::Overflow, Fault::DivideByZero, Fault::RemainderByZero];

pub(crate) struct Maker {
    dice: Dice,
    marks: usize,
    /// `SUSPENDS` in a program with a `control once` operation.
    suspends: u8,
}

impl Maker {
    pub(crate) const fn new(seed: u64, suspends: bool) -> Self {
        Self {
            dice: Dice(seed),
            marks: 0,
            suspends: if suspends { SUSPENDS } else { 0 },
        }
    }

    /// Inside `top`, which answers both effects and every fault.
    pub(crate) const fn top(&self) -> Place {
        Place(LEAVES_FIRST | LEAVES_SECOND | FAILS | self.suspends)
    }

    fn say(&mut self) -> Work {
        self.marks += 1;
        Work::Say(self.marks)
    }

    fn leaf(&mut self, place: Place) -> Work {
        let when = self.dice.roll(RUNS);
        match self.dice.roll(6) {
            0 | 1 if place.has(FAILS) => Work::Fail(self.dice.pick(FAULTS, Fault::Overflow), when),
            2 if place.has(LEAVES_FIRST) => Work::Leave(0, when),
            3 if place.has(LEAVES_SECOND) => Work::Leave(1, when),
            4 if place.has(ASKS) => Work::Ask,
            5 if place.has(STAYS) => Work::Stay(when),
            _ => self.say(),
        }
    }

    pub(crate) fn work(&mut self, place: Place, depth: usize) -> Work {
        if depth == 0 {
            return self.leaf(place);
        }
        let below = depth - 1;
        match self.dice.roll(12) {
            0..=2 => Work::Both(self.boxed(place, below), self.boxed(place, below)),
            3..=5 => {
                let inside = place.with(FAILS);
                Work::Try(self.boxed(inside, below), self.last(below))
            }
            6 | 7 => self.catch(place, below),
            8 | 9 => {
                let inside = place.with(ASKS);
                Work::Answer(
                    self.boxed(place.arm(), below.min(1)),
                    self.boxed(inside, below),
                    self.last(below),
                )
            }
            10 if place.has(SUSPENDS) => self.suspend(place, below.min(1)),
            _ => Work::Both(self.boxed(place, below), Box::new(self.leaf(place))),
        }
    }

    fn boxed(&mut self, place: Place, depth: usize) -> Box<Work> {
        Box::new(self.work(place, depth))
    }

    fn catch(&mut self, place: Place, depth: usize) -> Work {
        let which = self.dice.roll(2);
        let leaves = [LEAVES_FIRST, LEAVES_SECOND];
        let inside = place.with(leaves.get(which).copied().unwrap_or(LEAVES_FIRST));
        Work::Catch(
            which,
            self.boxed(place.arm(), depth.min(1)),
            self.boxed(inside, depth),
            self.last(depth),
        )
    }

    fn suspend(&mut self, place: Place, depth: usize) -> Work {
        let arm = place.arm();
        let body = place.without(SUSPENDS);
        let tried = body.with(FAILS);
        Work::Suspend(Box::new(Suspend {
            before: self.work(tried, depth),
            after: self.work(tried, depth),
            last: self.last(depth),
            tail: self.work(body, depth),
            arm_first: self.work(arm, depth),
            guarded: self.dice.roll(2) == 0,
            arm_last: self.work(arm, depth),
            outer_last: self.last(depth),
        }))
    }

    /// Two in three regions have a `finally`. It says something, and may do work
    /// that raises and answers its own exits.
    fn last(&mut self, depth: usize) -> Last {
        match self.dice.roll(3) {
            0 => None,
            1 => Some(Box::new(self.say())),
            _ => {
                let said = self.say();
                let closed = self.work(Place::CLOSED, depth.min(2));
                Some(Box::new(Work::Both(Box::new(said), Box::new(closed))))
            }
        }
    }

    /// Work on a fiber that may loop, and that answers everything itself.
    pub(crate) fn timed(&mut self, depth: usize) -> Work {
        let place = Place(STAYS | self.suspends);
        Work::Timed(self.boxed(place, depth))
    }
}

/// Every region is a function of its own, so that exits cross real calls.
pub(crate) struct Writer {
    pub(crate) source: String,
    functions: usize,
    /// How long a timed fiber may take, in milliseconds.
    deadline: usize,
}

impl Writer {
    pub(crate) fn new(deadline: usize, suspends: bool) -> Self {
        Self {
            source: format!("{}{HELPERS}", if suspends { PICK } else { "" }),
            functions: 0,
            deadline,
        }
    }

    fn function(&mut self, body: &str) -> String {
        self.functions += 1;
        let at = self.functions;
        self.line(&format!("fn w{at}(g) = {{\n {body}\n}}"));
        format!("w{at}(g)")
    }

    pub(crate) fn line(&mut self, code: &str) {
        let wrote = writeln!(self.source, "{code}");
        assert!(wrote.is_ok(), "a string takes any text");
    }

    fn last(&mut self, last: &Last) -> String {
        last.as_ref().map_or_else(String::new, |work| {
            format!("finally => quiet({})", self.written(work))
        })
    }

    fn after(&mut self, last: &Last) -> String {
        last.as_ref().map_or_else(String::new, |work| {
            format!(" finally {{ quiet({}) }}", self.written(work))
        })
    }

    pub(crate) fn written(&mut self, work: &Work) -> String {
        match work {
            Work::Say(mark) => format!("said(\"{mark}\")"),
            Work::Fail(Fault::Overflow, when) => format!("over(g, {when})"),
            Work::Fail(Fault::DivideByZero, when) => format!("halved(g, {when})"),
            Work::Fail(Fault::RemainderByZero, when) => format!("remains(g, {when})"),
            Work::Leave(which, when) => format!("leave{which}(g, {when})"),
            Work::Ask => "perform Ask.ask(g)".to_owned(),
            Work::Stay(when) => format!("stay(g, {when})"),
            Work::Both(first, second) => {
                let (first, second) = (self.written(first), self.written(second));
                self.function(&format!(
                    "let first = {first}\n let second = {second}\n \"${{first}}${{second}}\""
                ))
            }
            Work::Try(body, last) => {
                let (body, last) = (self.written(body), self.after(last));
                self.function(&format!("caught(try {{ {body} }}{last})"))
            }
            Work::Catch(which, arm, body, last) => {
                let (arm, body, last) = (self.written(arm), self.written(body), self.last(last));
                self.function(&format!(
                    "handle Leave{which} {{\n  stop why => {{\n   let done = {arm}\n   \"[${{why}}${{done}}]\"\n  }}\n  {last}\n }}\n {body}"
                ))
            }
            Work::Answer(arm, body, last) => {
                let (arm, body, last) = (self.written(arm), self.written(body), self.last(last));
                self.function(&format!(
                    "handle Ask {{\n  ask g => {arm}\n  {last}\n }}\n {body}"
                ))
            }
            Work::Suspend(parts) => self.suspend(parts),
            Work::Timed(body) => {
                let (body, deadline) = (self.written(body), self.deadline);
                self.function(&format!(
                    "ended(await(spawn(deadline: {deadline}) {{ {body} }}))"
                ))
            }
        }
    }

    fn suspend(&mut self, parts: &Suspend) -> String {
        let (before, after) = (self.written(&parts.before), self.written(&parts.after));
        let last = self.after(&parts.last);
        let tail = self.written(&parts.tail);
        let (first, second) = (
            self.written(&parts.arm_first),
            self.written(&parts.arm_last),
        );
        let outer = self.last(&parts.outer_last);
        let resumed = if parts.guarded {
            "caught(try { resume(k) })"
        } else {
            "resume(k)"
        };
        self.function(&format!(
            "handle Pick {{\n  pick k => {{\n   let first = {first}\n   let rest = {resumed}\n   let second = {second}\n   \"<${{first}}${{rest}}${{second}}>\"\n  }}\n  {outer}\n }}\n let held = caught(try {{\n  let before = {before}\n  let picked = perform Pick.pick(\"p\")\n  let after = {after}\n  \"${{before}}${{picked}}${{after}}\"\n }}{last})\n let tail = {tail}\n \"${{held}}${{tail}}\""
        ))
    }
}

const PICK: &str = "effect Pick { control once pick: fn(string) -> string }\n";
const HELPERS: &str = "effect Trail { note: fn(string) -> Unit }\n\
effect Leave0 { control abort stop: fn(string) -> never }\n\
effect Leave1 { control abort stop: fn(string) -> never }\n\
effect Ask { ask: fn(int) -> string }\n\
fn letter(f) = match f.kind {\n Overflow => \"O\"\n DivideByZero => \"D\"\n RemainderByZero => \"R\"\n}\n\
fn caught(r) = match r {\n Success { value } => \"(${value})\"\n Error { message } => letter(message)\n}\n\
fn ended(r) = match r {\n Success { value } => \"in time ${value}\"\n Error { message: _ } => \"late\"\n}\n\
fn said(mark) = {\n perform Trail.note(mark)\n \"s${mark}\"\n}\n\
fn quiet(_text: string) = {}\n\
fn hit(g, when) = if g == when { 1 } else { 0 }\n\
fn over(g, when) = \"o${9223372036854775806 + hit(g, when) + hit(g, when)}\"\n\
fn halved(g, when) = \"h${intDiv(8, 1 - hit(g, when))}\"\n\
fn remains(g, when) = \"r${8 % (1 - hit(g, when))}\"\n\
fn leave0(g, when) = if g == when { perform Leave0.stop(\"a${g}\") } else { \"l\" }\n\
fn leave1(g, when) = if g == when { perform Leave1.stop(\"b${g}\") } else { \"m\" }\n\
fn forever(n) -> string = forever(wrapAdd(n, 1))\n\
fn stay(g, when) = if g == when { forever(0) } else { \"q\" }\n\
fn top(g, work) = {\n mut trail = \"\"\n handle Trail { note mark => { trail = \"${trail}${mark};\" } }\n let answer = closed(g, work)\n \"${trail} ${answer}\"\n}\n\
fn closed(g, work) = {\n handle Leave0 { stop why => \"LEFT ${why}\" }\n handle Leave1 { stop why => \"LEFT ${why}\" }\n caught(try work(g))\n}\n";
