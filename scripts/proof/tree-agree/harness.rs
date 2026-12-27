// [MATH-CODE-TREE-AGREES] What the program that TreeAgree.lean writes stands on. `trees-agree-with-lean.sh` puts the
// generated Rust before this file and Lean's cases behind it.

/// Hands a value over the way the generated function takes it.
trait Give<'a, Taken> {
    fn give(&'a self) -> Taken;
}
impl<'a, T: Clone> Give<'a, T> for T {
    fn give(&'a self) -> T {
        self.clone()
    }
}
impl<'a, T> Give<'a, &'a T> for T {
    fn give(&'a self) -> &'a T {
        self
    }
}
impl<'a, T> Give<'a, &'a [T]> for Vec<T> {
    fn give(&'a self) -> &'a [T] {
        self
    }
}
impl<'a> Give<'a, &'a str> for String {
    fn give(&'a self) -> &'a str {
        self
    }
}
impl<'a, A, B> Give<'a, (&'a A, &'a B)> for (A, B) {
    fn give(&'a self) -> (&'a A, &'a B) {
        (&self.0, &self.1)
    }
}

/// The map with these entries, which Lean wrote in its own order. That has to be the order that Rust gives them.
fn in_order<T>(entries: Vec<(String, T)>) -> BTreeMap<String, T> {
    let rise = entries.windows(2).all(|two| two[0].0 < two[1].0);
    assert!(rise, "Lean's map is not in the order of a BTreeMap: {:?}", entries.iter().map(|one| &one.0).collect::<Vec<_>>());
    entries.into_iter().collect()
}

fn t(text: &str) -> String {
    text.to_owned()
}

/// Each definition with how often it was asked and how often it answered something else.
#[derive(Default)]
struct Asked(BTreeMap<&'static str, (usize, usize)>);

impl Asked {
    fn check<T: PartialEq + std::fmt::Debug>(&mut self, name: &'static str, inputs: &str, rust: T, lean: T) {
        let (asked, wrong) = self.0.entry(name).or_default();
        *asked += 1;
        if rust != lean {
            *wrong += 1;
            if *wrong == 1 {
                println!("differs: {name} {inputs}\n  Lean: {lean:?}\n  Rust: {rust:?}");
            }
        }
    }

    fn answer(&self) -> std::process::ExitCode {
        let all: usize = self.0.values().map(|(asked, _)| asked).sum();
        let wrong: Vec<&str> = self.0.iter().filter(|(_, (_, wrong))| *wrong > 0).map(|(name, _)| *name).collect();
        println!("{} definitions, {all} answers, {} definitions differ: {}", self.0.len(), wrong.len(), wrong.join(" "));
        std::process::ExitCode::from(u8::from(!wrong.is_empty() || all == 0))
    }
}
