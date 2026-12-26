//! What a `Result` holds outlives the `Result` when it is taken out, and lives
//! until its last read when it is only read.
//! [MEM-OWNERSHIP-STATIC-PATHS] [MEM-OWNERSHIP-STATIC-BORROWS]
//!
//! Random functions pass texts, answers and the records that hold them around,
//! and make other texts in between. The model works on Rust's own values. Under
//! `--memory=ownership` the compiler refuses a function that would need to count
//! owners: those are left out, and what it accepts has to be right.
use crate::bounded_program::run_within_budget;
use crate::dice::Dice;
use crate::prints::{assert_prints, assert_prints_under};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type Answer = Result<String, String>;
type Pair = [String; 2];
type Holder = (Answer, String);

#[derive(Clone, Default)]
struct Values {
    texts: BTreeMap<String, String>,
    answers: BTreeMap<String, Answer>,
    pairs: BTreeMap<String, Pair>,
    holders: BTreeMap<String, Holder>,
}

/// An expression, and what the model says it is.
struct Part<T> {
    code: String,
    value: Rc<dyn Fn(&Values) -> T>,
}

fn part<T>(code: String, value: impl Fn(&Values) -> T + 'static) -> Part<T> {
    let value = Rc::new(value);
    Part { code, value }
}

/// The names an expression may use, by what they hold.
#[derive(Clone)]
struct Names {
    texts: Vec<String>,
    answers: Vec<String>,
    pairs: Vec<String>,
    holders: Vec<String>,
}

impl Names {
    fn with_text(&self, name: &str) -> Self {
        let mut names = self.clone();
        names.texts.push(name.to_owned());
        names
    }
}

fn found<T: Clone + Default>(held: &BTreeMap<String, T>, name: &str) -> T {
    held.get(name).cloned().unwrap_or_default()
}

fn answer_in(values: &Values, name: &str) -> Answer {
    let missing = || Err(String::from("missing"));
    values.answers.get(name).cloned().unwrap_or_else(missing)
}

fn holder_in(values: &Values, name: &str) -> Holder {
    let missing = || (Err(String::from("missing")), String::new());
    values.holders.get(name).cloned().unwrap_or_else(missing)
}

fn either(answer: Answer) -> String {
    answer.unwrap_or_else(|message| message)
}

fn judged(text: &str, good: bool) -> Answer {
    if good {
        Ok(format!("{text}!"))
    } else {
        Err(format!("{text}?"))
    }
}

struct Maker {
    dice: Dice,
    made: usize,
}

impl Maker {
    fn next(&mut self) -> usize {
        self.made += 1;
        self.made
    }

    /// One of `names`, often the newest: what a `let` read is then read again.
    fn name(&mut self, names: &[String]) -> String {
        let at = self.dice.roll(names.len());
        let newest = names.last().filter(|_| self.dice.roll(2) == 0);
        newest
            .or_else(|| names.get(at))
            .cloned()
            .unwrap_or_default()
    }

    fn text(&mut self, names: &Names, depth: usize) -> Part<String> {
        let roll = self.dice.roll(if depth == 0 { 5 } else { 15 });
        match roll {
            0 | 1 => {
                let name = self.name(&names.texts);
                part(name.clone(), move |v| found(&v.texts, &name))
            }
            2 => {
                let number = self.next();
                part(format!("text({number})"), move |_| format!("t{number}"))
            }
            3 => self.field(names),
            4 => {
                let name = self.name(&names.holders);
                part(format!("{name}.tag"), move |v| holder_in(v, &name).1)
            }
            5 | 6 => self.taken(names, depth),
            7 | 8 => self.read(names, depth),
            9 => self.fallback(names, depth),
            10 => self.listed(names, depth),
            11 => self.made_field(names, depth),
            12 => self.picked(names, depth),
            13 => {
                let inner = self.text(names, depth - 1);
                part(format!("same({})", inner.code), move |v| (inner.value)(v))
            }
            _ => {
                let (a, b) = (self.text(names, depth - 1), self.text(names, depth - 1));
                part(format!("both({}, {})", a.code, b.code), move |v| {
                    format!("{}+{}", (a.value)(v), (b.value)(v))
                })
            }
        }
    }

    /// A helper answers one of its two arguments: it makes nothing itself.
    fn picked(&mut self, names: &Names, depth: usize) -> Part<String> {
        let (a, b) = (self.text(names, depth - 1), self.text(names, depth - 1));
        let first = self.dice.roll(2) == 0;
        let code = format!("pick({}, {}, {first})", a.code, b.code);
        let (chosen, _) = if first { (a, b) } else { (b, a) };
        part(code, move |v| (chosen.value)(v))
    }

    fn field(&mut self, names: &Names) -> Part<String> {
        let (name, at) = (self.name(&names.pairs), self.dice.roll(2));
        let field = ["name", "note"].get(at).copied().unwrap_or("name");
        part(format!("{name}.{field}"), move |v| {
            found(&v.pairs, &name).get(at).cloned().unwrap_or_default()
        })
    }

    /// A field of a value that nothing else holds.
    fn made_field(&mut self, names: &Names, depth: usize) -> Part<String> {
        let pair = self.pair(names, depth - 1);
        let at = self.dice.roll(2);
        let field = ["name", "note"].get(at).copied().unwrap_or("name");
        part(format!("({}).{field}", pair.code), move |v| {
            (pair.value)(v).get(at).cloned().unwrap_or_default()
        })
    }

    /// The message itself leaves the match, or on one path a text that others hold.
    fn taken(&mut self, names: &Names, depth: usize) -> Part<String> {
        let answer = self.answer(names, depth - 1);
        let other = (self.dice.roll(2) == 0).then(|| self.name(&names.texts));
        // In that arm the name `message` is the arm's own.
        let other = other.filter(|name| name != "message");
        let code = format!(
            "(match {} {{ Success {{ value }} => value  Error {{ message }} => {} }})",
            answer.code,
            other.as_deref().unwrap_or("message")
        );
        part(code, move |v| {
            (answer.value)(v).unwrap_or_else(|message| {
                other.as_ref().map_or(message, |name| found(&v.texts, name))
            })
        })
    }

    /// The arms read the message, perhaps more than once, perhaps not at all.
    fn read(&mut self, names: &Names, depth: usize) -> Part<String> {
        let answer = self.answer(names, depth - 1);
        let good = self.text(&names.with_text("value"), depth - 1);
        let bad = self.text(&names.with_text("message"), depth - 1);
        // In a block the message is read again after other statements ended.
        let arms = if self.dice.roll(2) == 0 {
            let (value, message) = (format!("v{}", self.next()), format!("v{}", self.next()));
            format!(
                "Success {{ value }} => {{\n let {value} = {}\n let {value}n = noise(1)\n both(value, {value})\n }}\n Error {{ message }} => {{\n let {message} = {}\n let {message}n = noise(2)\n both({message}, message)\n }}",
                good.code, bad.code
            )
        } else {
            let (good, bad) = (&good.code, &bad.code);
            format!("Success {{ value }} => both(value, {good})  Error {{ message }} => both({bad}, message)")
        };
        let code = format!("(match {} {{ {arms} }})", answer.code);
        part(code, move |v| {
            let mut v = v.clone();
            match (answer.value)(&v) {
                Ok(value) => {
                    drop(v.texts.insert("value".to_owned(), value.clone()));
                    format!("{value}+{}", (good.value)(&v))
                }
                Err(message) => {
                    drop(v.texts.insert("message".to_owned(), message.clone()));
                    format!("{}+{message}", (bad.value)(&v))
                }
            }
        })
    }

    fn fallback(&mut self, names: &Names, depth: usize) -> Part<String> {
        let answer = self.answer(names, depth - 1);
        let other = self.text(names, depth - 1);
        part(format!("({} ?: {})", answer.code, other.code), move |v| {
            (answer.value)(v).unwrap_or_else(|_| (other.value)(v))
        })
    }

    /// An answer read out of a list of two, at an index that may be outside it.
    fn listed(&mut self, names: &Names, depth: usize) -> Part<String> {
        let (a, b) = (self.answer(names, depth - 1), self.answer(names, depth - 1));
        let (at, other) = (self.dice.roll(3), self.text(names, depth - 1));
        let code = format!(
            "(match listGet([{}, {}], {at}) {{ Success {{ value }} => either(value)  _ => {} }})",
            a.code, b.code, other.code
        );
        part(code, move |v| match at {
            0 => either((a.value)(v)),
            1 => either((b.value)(v)),
            _ => (other.value)(v),
        })
    }

    fn answer(&mut self, names: &Names, depth: usize) -> Part<Answer> {
        match self.dice.roll(if depth == 0 { 4 } else { 8 }) {
            0 | 1 => {
                let name = self.name(&names.answers);
                part(name.clone(), move |v| answer_in(v, &name))
            }
            2 => {
                let name = self.name(&names.holders);
                part(format!("{name}.held"), move |v| holder_in(v, &name).0)
            }
            3 => {
                let (name, good) = (self.name(&names.texts), self.dice.roll(2) == 0);
                part(format!("judge({name}, {good})"), move |v| {
                    judged(&found(&v.texts, &name), good)
                })
            }
            4 => {
                let inner = self.text(names, depth - 1);
                let code = format!("Success {{ value: {} }}", inner.code);
                part(code, move |v| Ok((inner.value)(v)))
            }
            5 => {
                let inner = self.text(names, depth - 1);
                let code = format!("Error {{ message: {} }}", inner.code);
                part(code, move |v| Err((inner.value)(v)))
            }
            _ => {
                let (inner, good) = (self.holder(names, depth - 1), self.dice.roll(2) == 0);
                if good {
                    return part(format!("({}).held", inner.code), move |v| {
                        (inner.value)(v).0
                    });
                }
                let text = self.text(names, depth - 1);
                part(format!("judge({}, false)", text.code), move |v| {
                    judged(&(text.value)(v), false)
                })
            }
        }
    }

    fn pair(&mut self, names: &Names, depth: usize) -> Part<Pair> {
        let old = self.name(&names.pairs);
        match self.dice.roll(3) {
            0 => part(old.clone(), move |v| found(&v.pairs, &old)),
            1 => {
                let name = self.text(names, depth.saturating_sub(1));
                part(format!("{old} {{ name: {} }}", name.code), move |v| {
                    let [_, note] = found(&v.pairs, &old);
                    [(name.value)(v), note]
                })
            }
            _ => {
                let depth = depth.saturating_sub(1);
                let (name, note) = (self.text(names, depth), self.text(names, depth));
                let code = format!("Pair {{ name: {}, note: {} }}", name.code, note.code);
                part(code, move |v| [(name.value)(v), (note.value)(v)])
            }
        }
    }

    fn holder(&mut self, names: &Names, depth: usize) -> Part<Holder> {
        if self.dice.roll(3) == 0 {
            let name = self.name(&names.holders);
            return part(name.clone(), move |v| holder_in(v, &name));
        }
        let depth = depth.saturating_sub(1);
        let (held, tag) = (self.answer(names, depth), self.text(names, depth));
        let code = format!("Holder {{ held: {}, tag: {} }}", held.code, tag.code);
        part(code, move |v| ((held.value)(v), (tag.value)(v)))
    }
}

/// One `let`: it runs in the model by adding its name.
type Step = Box<dyn Fn(&mut Values)>;

/// A function of a text, an answer, a pair and a holder that answers a text.
struct Function {
    code: String,
    steps: Vec<Step>,
    last: Part<String>,
}

fn function(maker: &mut Maker, at: usize) -> Function {
    let own = |name: &str| vec![name.to_owned()];
    let mut names = Names {
        texts: own("t"),
        answers: own("r"),
        pairs: own("p"),
        holders: own("h"),
    };
    let mut lines = String::new();
    let mut steps: Vec<Step> = Vec::new();
    for _ in 0..maker.dice.roll(5) {
        let (name, depth) = (format!("v{}", maker.next()), 1 + maker.dice.roll(2));
        let (code, step) = binding(maker, &mut names, &name, depth);
        // Nothing but the binding says what a bare `Error` could have held.
        let bare = code.starts_with("Success {") || code.starts_with("Error {");
        let note = if bare { ": Result<string, string>" } else { "" };
        lines = format!("{lines}  let {name}{note} = {code}\n");
        if maker.dice.roll(3) == 0 {
            // Freed memory is handed out again, over whatever still reads it.
            lines = format!("{lines}  let {name}n = noise({at})\n");
        }
        steps.push(step);
    }
    let last = maker.text(&names, 2);
    let code = format!(
        "fn f{at}(t: string, r: Result<string, string>, p: Pair, h: Holder) -> string = {{\n{lines}  {}\n}}\n",
        last.code
    );
    Function { code, steps, last }
}

/// What a `let` binds, and the step that binds it in the model.
fn binding(maker: &mut Maker, names: &mut Names, name: &str, depth: usize) -> (String, Step) {
    let key = name.to_owned();
    let kind = maker.dice.roll(5);
    match kind {
        0 | 1 => {
            let made = maker.text(names, depth);
            names.texts.push(key.clone());
            let step = move |v: &mut Values| drop(v.texts.insert(key.clone(), (made.value)(v)));
            (made.code, Box::new(step))
        }
        2 => {
            let made = maker.answer(names, depth);
            names.answers.push(key.clone());
            let step = move |v: &mut Values| drop(v.answers.insert(key.clone(), (made.value)(v)));
            (made.code, Box::new(step))
        }
        3 => {
            let made = maker.pair(names, depth);
            names.pairs.push(key.clone());
            let step = move |v: &mut Values| drop(v.pairs.insert(key.clone(), (made.value)(v)));
            (made.code, Box::new(step))
        }
        _ => {
            let made = maker.holder(names, depth);
            names.holders.push(key.clone());
            let step = move |v: &mut Values| drop(v.holders.insert(key.clone(), (made.value)(v)));
            (made.code, Box::new(step))
        }
    }
}

impl Function {
    /// What it answers for arguments made from `good`.
    fn answer(&self, good: bool) -> String {
        let one = |name: &str| name.to_owned();
        let mut values = Values::default();
        drop(values.texts.insert(one("t"), one("t0")));
        drop(values.answers.insert(one("r"), judged("t1", good)));
        drop(values.pairs.insert(one("p"), [one("t2"), one("t3")]));
        let held = (judged("t4", !good), one("t5"));
        drop(values.holders.insert(one("h"), held));
        for step in &self.steps {
            step(&mut values);
        }
        (self.last.value)(&values)
    }
}

const TYPES: &str = "type Pair = { name: string, note: string }\n\
type Holder = { held: Result<string, string>, tag: string }\n\
fn text(k: int) -> string = \"t${k}\"\n\
fn same(t: string) -> string = t\n\
fn both(a: string, b: string) -> string = \"${a}+${b}\"\n\
fn pick(a: string, b: string, first: bool) -> string = if first { a } else { b }\n\
fn noise(n: int) -> int = length(\"noise${n}noise${n}\")\n\
fn judge(t: string, good: bool) -> Result<string, string> = if good { Success { value: \"${t}!\" } } else { Error { message: \"${t}?\" } }\n\
fn either(r: Result<string, string>) -> string = match r { Success { value } => value  Error { message } => message }\n";

/// The program that calls each function with both kinds of answer, and its lines.
fn program<'a>(functions: impl Iterator<Item = (usize, &'a Function)>) -> (String, Vec<String>) {
    let (mut source, mut calls) = (TYPES.to_owned(), String::new());
    let mut expected = Vec::new();
    for (at, function) in functions {
        source.push_str(&function.code);
        for good in [true, false] {
            calls = format!(
                "{calls}print(f{at}(text(0), judge(text(1), {good}), Pair {{ name: text(2), note: text(3) }}, Holder {{ held: judge(text(4), {}), tag: text(5) }}))\n",
                !good
            );
            expected.push(function.answer(good));
        }
    }
    (source + &calls, expected)
}

fn functions() -> Vec<Function> {
    let mut maker = Maker {
        dice: Dice(0x9E37_79B9_7F4A_7C15),
        made: 5,
    };
    (0..400).map(|at| function(&mut maker, at)).collect()
}

/// The functions that `--memory=ownership` refuses in `source`. It names each.
fn refused(source: &str) -> std::io::Result<BTreeSet<usize>> {
    let args = ["--llvm", "--no-warnings", "--memory=ownership"];
    let run = run_within_budget("messages_refused", source, &args, &[])?;
    let named = run
        .stderr
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let name = line.split("second owner in `f").nth(1)?;
            name.split('`').next()?.parse().ok()
        });
    let all: Option<BTreeSet<usize>> = named.collect();
    assert!(all.is_some(), "a helper is refused: {}", run.stderr);
    Ok(all.unwrap_or_default())
}

#[test]
fn a_message_outlives_its_result_and_every_read_of_it() {
    let functions = functions();
    let (source, expected) = program(functions.iter().enumerate());
    assert_prints("messages", &source, &expected);
}

#[test]
fn a_message_needs_no_count_of_its_owners_where_the_compiler_says_so() -> std::io::Result<()> {
    let functions = functions();
    let (source, _) = program(functions.iter().enumerate());
    let refused = refused(&source)?;
    let accepted = functions
        .iter()
        .enumerate()
        .filter(|(at, _)| !refused.contains(at));
    let (source, expected) = program(accepted);
    assert!(expected.len() > 200, "only {} lines", expected.len());
    assert_prints_under("ownership", "messages", &source, &expected);
    Ok(())
}
