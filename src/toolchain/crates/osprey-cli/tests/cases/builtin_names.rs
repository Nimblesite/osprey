//! Every builtin under a second name [BUILTIN-VALUES]: an alias, a function's
//! answer, an argument, a mutable binding and a list element all answer what
//! the direct call answers. The programs come from the builtin table, so a new
//! builtin is covered without being named here.

use super::{finished, osprey, Scratch};
use osprey_types::{builtin_function_type, builtin_names, Type};
use std::process::Command;

/// Not swept. `await` is a keyword, `checkAll` and `expectAll` read the list
/// literal written in their call, nothing here says what a `List()` holds, and
/// a function that takes C's callback as a parameter cannot show that it ends.
const NOT_SWEPT: [&str; 6] = [
    "List",
    "await",
    "checkAll",
    "expectAll",
    "spawnArgv",
    "spawnProcess",
];

/// Built and not run: a new time, random value or handle at each call, assertions that
/// fail or count themselves, and signal queries, which read the callback written
/// in their own call.
const ANSWERS_DIFFER: [&str; 19] = [
    "__jsonDecodeOpen",
    "__jsonDecodePythonOpen",
    "__jsonWriterOpen",
    "check",
    "checkFalse",
    "checkTrue",
    "expect",
    "expectError",
    "expectFalse",
    "expectTrue",
    "jsonParse",
    "monotonicMillis",
    "nowUnixMillis",
    "random",
    "randomBelow",
    "secureRandomBytes",
    "signalDependencies",
    "signalSnapshot",
    "test",
];

/// How many builtins the sweep must decide. Raise it when the table grows.
const DECIDED_AT_LEAST: usize = 244;

/// How many calls, over all the rounds of values, it must decide.
const CALLS_AT_LEAST: usize = 1249;

/// The separator between one spelling's output and the next.
const NEXT: &str = "== next spelling";

/// The separator between one round's output and the next.
const ROUND: &str = "== next round";

/// The values one round of calls is made with. `open` stands where any type
/// will do.
struct Round {
    open: &'static str,
    int: &'static str,
    float: &'static str,
    text: &'static str,
    truth: &'static str,
}

const ROUNDS: [Round; 6] = [
    Round {
        open: "3",
        int: "7",
        float: "0.5",
        text: "4",
        truth: "true",
    },
    Round {
        open: "0.5",
        int: "1",
        float: "1.0",
        text: " a b ",
        truth: "false",
    },
    Round {
        open: "0",
        int: "0",
        float: "0.0",
        text: "",
        truth: "false",
    },
    Round {
        open: "-2",
        int: "-3",
        float: "-2.25",
        text: "-12",
        truth: "true",
    },
    Round {
        open: "9223372036854775807",
        int: "255",
        float: "12345.75",
        text: "a,b,,c",
        truth: "false",
    },
    Round {
        open: "\"é\"",
        int: "2",
        float: "-0.0",
        text: "héllo, wörld 🐦",
        truth: "true",
    },
];

/// An argument of type `ty` as source text.
fn argument(ty: &Type, round: &Round) -> Option<String> {
    let (name, args) = match ty {
        Type::Var(_) => return Some(round.open.to_owned()),
        Type::Fun { params, ret } => return callback(params, ret, round),
        Type::Con { name, args } => (name.as_str(), args.as_slice()),
        _ => return None,
    };
    Some(match (name, args) {
        ("int", _) => round.int.to_owned(),
        ("int16", _) => "satSub(toInt16(7), toInt16(0))".to_owned(),
        ("int32", _) => "satSub(toInt32(7), toInt32(0))".to_owned(),
        ("float", _) => round.float.to_owned(),
        ("float32", _) => format!("toFloat32({})", round.float),
        ("float16", _) => format!("toFloat16({})", round.float),
        ("string" | "any", _) => format!("\"{}\"", round.text),
        ("bool", _) => round.truth.to_owned(),
        ("Unit", _) => "print(\"called\")".to_owned(),
        ("Iterator", _) => "range(0, 3)".to_owned(),
        ("List", [element]) => format!("[{0}, {0}]", argument(element, round)?),
        ("Map", [_, value]) => format!("{{ \"k\": {} }}", argument(value, round)?),
        ("Result", [value, _]) => format!("Success {{ value: {} }}", argument(value, round)?),
        ("Channel", _) => "Channel(1)".to_owned(),
        ("Fiber", _) => format!("(spawn {})", round.open),
        ("GpuBuffer", [element]) => format!("toGpu([{0}, {0}])", argument(element, round)?),
        _ => return None,
    })
}

fn callback(params: &[Type], ret: &Type, round: &Round) -> Option<String> {
    let names: Vec<_> = (0..params.len()).map(|index| format!("p{index}")).collect();
    let answer = match (ret, params) {
        (Type::Var(_), [Type::Var(_), ..]) => "p0".to_owned(),
        _ => argument(ret, round)?,
    };
    Some(format!("|{}| => {answer}", names.join(", ")))
}

/// One builtin with arguments that fit its signature.
struct Case {
    name: String,
    arguments: Vec<String>,
    unit: bool,
}

impl Case {
    fn of(name: &str, round: &Round) -> Option<Self> {
        let Type::Fun { params, ret } = builtin_function_type(name)? else {
            return None;
        };
        let arguments: Option<Vec<_>> = params.iter().map(|ty| argument(ty, round)).collect();
        Some(Self {
            name: name.to_owned(),
            arguments: arguments?,
            unit: matches!(ret.as_ref(), Type::Con { name, .. } if name == "Unit"),
        })
    }

    /// Print what calling `callee` answers, or that it faults.
    fn shown(&self, callee: &str, faults: bool) -> String {
        let call = format!("{callee}({})", self.arguments.join(", "));
        match (faults, self.unit) {
            (false, true) => format!("{call}\n"),
            (false, false) => format!("print(\"${{{call}}}\")\n"),
            (true, unit) => {
                let value = if unit { "done" } else { "${value}" };
                format!(
                    "match try ({call}) {{ Success {{ value }} => print(\"{value}\") \
                     Error {{ message }} => print(\"fault\") }}\n"
                )
            }
        }
    }

    fn direct(&self, faults: bool) -> String {
        self.shown(&self.name, faults)
    }

    /// The direct call, then the same call through every other spelling. `at`
    /// keeps the names of one round apart from the next.
    fn spelled(&self, faults: bool, at: usize) -> String {
        let (name, arguments) = (&self.name, &self.arguments);
        let handed: Vec<_> = (0..arguments.len()).map(|at| format!("q{at}")).collect();
        let formals = [vec!["f".to_owned()], handed.clone()].concat().join(", ");
        let applied = Self {
            name: name.clone(),
            arguments: [vec![name.clone()], arguments.clone()].concat(),
            unit: self.unit,
        };
        let mut program = format!(
            "fn picked{at}() = {name}\nfn applied{at}({formals}) = f({})\nlet alias{at} = {name}\n\
             let second{at} = alias{at}\nlet answered{at} = picked{at}()\n\
             mut changing{at} = {name}\nlet held{at} = [{name}]\n",
            handed.join(", ")
        );
        program.push_str(&self.direct(faults));
        for call in [
            self.shown(&format!("alias{at}"), faults),
            self.shown(&format!("second{at}"), faults),
            self.shown(&format!("answered{at}"), faults),
            self.shown(&format!("changing{at}"), faults),
            applied.shown(&format!("applied{at}"), faults),
            format!(
                "match held{at} {{ [kept] => {{ {} }} _ => print(\"empty\") }}\n",
                self.shown("kept", faults).trim_end()
            ),
        ] {
            program.extend(["print(\"", NEXT, "\")\n", &call]);
        }
        program
    }
}

/// Whether a function that makes the direct call reaches outside the program,
/// as the checker reports it. Such a program is built and not run.
fn reaches_outside(case: &Case) -> bool {
    let call = format!("{}({})", case.name, case.arguments.join(", "));
    let parsed = osprey_syntax::parse_program(&format!("fn probe() = {call}\n"));
    let types = osprey_types::infer_program(&parsed.program);
    let probe = types.function_effects.get("probe");
    probe.is_none_or(|effects| !effects.runtime_builtins.is_empty())
}

pub(super) fn command(scratch: &Scratch, file: &str, source: &str, flags: &[&str]) -> Command {
    let path = scratch.write(file, source);
    let mut command = osprey();
    let _ = command.current_dir(&scratch.0).arg(path);
    let _ = command.args(["--quiet", "--no-warnings"]).args(flags);
    command
}

/// What the compiler says of `source`, or nothing once it builds.
fn refusal(scratch: &Scratch, file: &str, source: &str) -> Option<String> {
    let (code, _, stderr) = finished(&mut command(scratch, file, source, &["--llvm"]));
    (code != Some(0)).then_some(stderr)
}

/// The rounds a direct call of `name` can be written with, and whether that
/// call has to handle a fault.
fn written(scratch: &Scratch, name: &str) -> Vec<(Case, bool)> {
    let file = format!("{name}.osp");
    let cases = ROUNDS.iter().filter_map(|round| Case::of(name, round));
    cases
        .filter_map(|case| {
            let faults = [false, true]
                .into_iter()
                .find(|faults| refusal(scratch, &file, &case.direct(*faults)).is_none())?;
            Some((case, faults))
        })
        .collect()
}

/// One program that makes every round's call through every spelling.
fn program(cases: &[(Case, bool)], faults: bool) -> String {
    let rounds = cases.iter().enumerate();
    let rounds: Vec<_> = rounds
        .map(|(at, (case, direct))| case.spelled(faults || *direct, at))
        .collect();
    rounds.join(&format!("print(\"{ROUND}\")\n"))
}

/// Whether every round answers the same through all seven spellings.
fn same(stdout: &str, rounds: usize) -> bool {
    let each: Vec<_> = stdout.split(&format!("{ROUND}\n")).collect();
    each.len() == rounds
        && each.iter().all(|round| {
            let spellings: Vec<_> = round.split(&format!("{NEXT}\n")).collect();
            spellings.len() == 7
                && spellings
                    .iter()
                    .all(|answer| Some(answer) == spellings.first())
        })
}

/// How many rounds of `name` could be written, and what went wrong.
fn verdict(scratch: &Scratch, name: &str) -> (usize, Vec<String>) {
    let file = format!("{name}.osp");
    let cases = written(scratch, name);
    if cases.is_empty() {
        return (0, Vec::new());
    }
    let mut source = program(&cases, false);
    if let Some(said) = refusal(scratch, &file, &source) {
        source = program(&cases, true);
        if refusal(scratch, &file, &source).is_some() {
            return (cases.len(), vec![format!("{name} does not build: {said}")]);
        }
    }
    if ANSWERS_DIFFER.contains(&name) || cases.iter().any(|(case, _)| reaches_outside(case)) {
        return (cases.len(), Vec::new());
    }
    let answers = ["gc", "arc"].map(|memory| {
        let flags = ["--run", &format!("--memory={memory}")];
        let (code, stdout, stderr) = finished(&mut command(scratch, &file, &source, &flags));
        let well = same(&stdout, cases.len()) && code == Some(0) && stderr.is_empty();
        (!well).then(|| format!("{name} under {memory}, exit {code:?}: {source}{stdout}{stderr}"))
    });
    (cases.len(), answers.into_iter().flatten().collect())
}

#[test]
fn every_builtin_answers_the_same_under_a_second_name() {
    let scratch = Scratch::new("builtin_names");
    let mut names = builtin_names();
    names.retain(|name| !NOT_SWEPT.contains(&name.as_str()));
    let decided: Vec<_> = std::thread::scope(|threads| {
        let share = names.len().div_ceil(4);
        let running: Vec<_> = names
            .chunks(share)
            .map(|names| {
                let scratch = &scratch;
                threads.spawn(move || {
                    let verdicts = names.iter().map(|name| verdict(scratch, name));
                    verdicts.collect::<Vec<_>>()
                })
            })
            .collect();
        let done = running
            .into_iter()
            .map(|share| share.join().expect("sweep"));
        done.flatten().collect()
    });
    let wrong: Vec<_> = decided
        .iter()
        .flat_map(|(_, wrong)| wrong.clone())
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let builtins = decided.iter().filter(|(count, _)| *count > 0).count();
    let calls: usize = decided.iter().map(|(count, _)| count).sum();
    assert!(
        builtins >= DECIDED_AT_LEAST && calls >= CALLS_AT_LEAST,
        "{builtins} builtins and {calls} calls decided"
    );
}
