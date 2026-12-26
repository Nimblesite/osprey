//! `try` catches arithmetic faults and nothing else, an exit goes to the region
//! that answers for the code that raised it, and each `finally` on the way runs
//! once. [ERR-MODEL-SEVEN], [EFFECTS-ARM-SCOPE], [EFFECTS-FINALIZATION], [ERR-DEADLINE]
//!
//! The model walks the same work as the program. Every `try` and `handle` gets
//! a number when it is entered, and an exit names the one it goes to: the
//! innermost around the code that raises it, where an arm's code lies outside
//! its own `handle`.
use crate::fault::Fault;
use crate::work::{Last, Maker, Suspend, Work, Writer, RUN_NUMBERS};
use std::rc::Rc;

/// Why a piece of work has no answer, and which region answers for it.
#[derive(Clone)]
enum Exit {
    Failed(usize, Fault),
    Left(usize, String),
    Late,
}

type Answer = Result<String, Exit>;

/// The regions around a piece of code.
#[derive(Clone, Default)]
struct Around<'a> {
    tried: usize,
    left: [usize; 2],
    ask: Option<Rc<(&'a Work, Around<'a>)>>,
}

struct Run {
    number: usize,
    trail: String,
    regions: usize,
}

impl Run {
    fn enter(&mut self) -> usize {
        self.regions += 1;
        self.regions
    }

    fn finish(&mut self, last: &Last, around: &Around<'_>) {
        if let Some(work) = last {
            assert!(
                self.answer(work, around).is_ok(),
                "a `finally` answers for its own exits"
            );
        }
    }

    fn answer<'a>(&mut self, work: &'a Work, around: &Around<'a>) -> Answer {
        match work {
            Work::Say(mark) => {
                self.trail.push_str(&mark.to_string());
                self.trail.push(';');
                Ok(format!("s{mark}"))
            }
            Work::Fail(fault, when) if *when == self.number => {
                Err(Exit::Failed(around.tried, *fault))
            }
            Work::Fail(Fault::Overflow, _) => Ok("o9223372036854775806".to_owned()),
            Work::Fail(Fault::DivideByZero, _) => Ok("h8".to_owned()),
            Work::Fail(Fault::RemainderByZero, _) => Ok("r0".to_owned()),
            Work::Leave(which, when) if *when == self.number => {
                let name = if *which == 0 { "a" } else { "b" };
                Err(Exit::Left(
                    around.left.get(*which).copied().unwrap_or(0),
                    format!("{name}{}", self.number),
                ))
            }
            Work::Leave(which, _) => Ok(if *which == 0 { "l" } else { "m" }.to_owned()),
            Work::Ask => {
                let asked = around.ask.clone();
                asked.map_or_else(
                    || Ok("nothing answers".to_owned()),
                    |asked| self.answer(asked.0, &asked.1),
                )
            }
            Work::Stay(when) if *when == self.number => Err(Exit::Late),
            Work::Stay(_) => Ok("q".to_owned()),
            Work::Both(first, second) => {
                let first = self.answer(first, around)?;
                Ok(first + &self.answer(second, around)?)
            }
            Work::Try(body, last) => {
                self.tried(around, last, |run, inside| run.answer(body, inside))
            }
            Work::Catch(which, arm, body, last) => self.caught(*which, arm, body, last, around),
            Work::Answer(arm, body, last) => {
                let mut inside = around.clone();
                inside.ask = Some(Rc::new((arm, around.clone())));
                let answer = self.answer(body, &inside);
                self.finish(last, around);
                answer
            }
            Work::Suspend(parts) => self.suspended(parts, around),
            Work::Timed(body) => match self.answer(body, &Around::default()) {
                Ok(text) => Ok(format!("in time {text}")),
                Err(Exit::Late) => Ok("late".to_owned()),
                Err(other) => Err(other),
            },
        }
    }

    /// `caught(try { body } finally { last })`.
    fn tried<'a>(
        &mut self,
        around: &Around<'a>,
        last: &'a Last,
        body: impl FnOnce(&mut Self, &Around<'a>) -> Answer,
    ) -> Answer {
        let region = self.enter();
        let inside = Around {
            tried: region,
            ..around.clone()
        };
        let answer = body(self, &inside);
        self.finish(last, around);
        written(region, answer)
    }

    fn caught<'a>(
        &mut self,
        which: usize,
        arm: &'a Work,
        body: &'a Work,
        last: &'a Last,
        around: &Around<'a>,
    ) -> Answer {
        let region = self.enter();
        let mut inside = around.clone();
        if let Some(left) = inside.left.get_mut(which) {
            *left = region;
        }
        let answer = match self.answer(body, &inside) {
            Err(Exit::Left(to, why)) if to == region => self
                .answer(arm, around)
                .map(|done| format!("[{why}{done}]")),
            other => other,
        };
        self.finish(last, around);
        answer
    }

    /// The arm runs where the body stops. An exit of the arm drops the rest of
    /// the body, whose `finally` still runs.
    fn suspended<'a>(&mut self, parts: &'a Suspend, around: &Around<'a>) -> Answer {
        let region = self.enter();
        let inside = Around {
            tried: region,
            ..around.clone()
        };
        let answer = match self.answer(&parts.before, &inside) {
            Ok(before) => self.arm(parts, around, region, &before),
            stopped => {
                self.finish(&parts.last, around);
                self.tail(parts, written(region, stopped), around)
            }
        };
        self.finish(&parts.outer_last, around);
        answer
    }

    fn tail<'a>(&mut self, parts: &'a Suspend, held: Answer, around: &Around<'a>) -> Answer {
        Ok(held? + &self.answer(&parts.tail, around)?)
    }

    fn arm<'a>(
        &mut self,
        parts: &'a Suspend,
        around: &Around<'a>,
        region: usize,
        before: &str,
    ) -> Answer {
        let first = self.answer(&parts.arm_first, around);
        if first.is_err() {
            self.finish(&parts.last, around);
            return first;
        }
        let rest = if parts.guarded {
            self.tried(around, &None, |run, held| {
                run.resumed(parts, held, region, before)
            })
        } else {
            self.resumed(parts, around, region, before)
        };
        let (first, rest) = (first?, rest?);
        let second = self.answer(&parts.arm_last, around)?;
        Ok(format!("<{first}{rest}{second}>"))
    }

    /// The body from the operation to its end, with the regions around `resume`.
    fn resumed<'a>(
        &mut self,
        parts: &'a Suspend,
        around: &Around<'a>,
        region: usize,
        before: &str,
    ) -> Answer {
        let inside = Around {
            tried: region,
            ..around.clone()
        };
        let after = self
            .answer(&parts.after, &inside)
            .map(|after| format!("{before}p{after}"));
        self.finish(&parts.last, around);
        self.tail(parts, written(region, after), around)
    }
}

/// The `Result` of the `try` that is `region`, written out.
fn written(region: usize, answer: Answer) -> Answer {
    match answer {
        Ok(text) => Ok(format!("({text})")),
        Err(Exit::Failed(to, fault)) if to == region => Ok(fault.letter().to_owned()),
        other => other,
    }
}

/// `top`: both effects and every fault are answered, and the trail comes first.
fn whole(work: &Work, number: usize) -> String {
    let mut run = Run {
        number,
        trail: String::new(),
        regions: 0,
    };
    let left = [run.enter(), run.enter()];
    let tried = run.enter();
    let around = Around {
        tried,
        left,
        ask: None,
    };
    let answer = match written(tried, run.answer(work, &around)) {
        Ok(text) => text,
        Err(Exit::Left(_, why)) => format!("LEFT {why}"),
        Err(_) => "nothing answers".to_owned(),
    };
    format!("{} {answer}", run.trail)
}

/// The program that prints every run of every piece of work, and what it prints.
/// The compiler lowers a `finally` in another way as soon as the program has a
/// `control once` operation, so `suspends` programs and others are both tried.
fn check(name: &str, works: &[Work], suspends: bool) {
    let mut writer = Writer::new(DEADLINE, suspends);
    let mut expected = Vec::new();
    for (at, work) in works.iter().enumerate() {
        let call = writer.written(work);
        writer.line(&format!("fn show{at}() = {{"));
        for number in RUN_NUMBERS {
            writer.line(&format!(" print(top({number}, fn(g) => {call}))"));
            expected.push(whole(work, number));
        }
        writer.line(&format!("}}\nshow{at}()"));
    }
    crate::prints::assert_prints(name, &writer.source, &expected);
}

/// Milliseconds: enough for any piece of work that ends.
const DEADLINE: usize = 400;

fn check_exits(name: &str, seed: u64, suspends: bool) {
    let mut maker = Maker::new(seed, suspends);
    let works: Vec<Work> = (0..32).map(|_| maker.work(maker.top(), 4)).collect();
    check(name, &works, suspends);
}

fn check_deadlines(name: &str, seed: u64, suspends: bool) {
    let mut maker = Maker::new(seed, suspends);
    let works: Vec<Work> = (0..24).map(|_| maker.timed(3)).collect();
    check(name, &works, suspends);
}

#[test]
fn every_exit_reaches_the_region_that_answers_for_it() {
    check_exits("scope_exits", 0x9E37_79B9_7F4A_7C15, false);
}

#[test]
fn every_exit_finds_its_region_when_arms_hold_the_body() {
    check_exits("scope_exits_once", 0x2545_F491_4F6C_DD1D, true);
}

#[test]
fn a_deadline_passes_every_try_and_runs_every_finally() {
    check_deadlines("scope_deadlines", 0xD1B5_4A32_D192_ED03, false);
}

#[test]
fn a_deadline_ends_a_body_that_an_arm_holds() {
    check_deadlines("scope_deadlines_once", 0x9FB2_1C65_1E98_DF25, true);
}
