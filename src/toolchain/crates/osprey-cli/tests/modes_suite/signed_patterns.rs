//! [PATTERN-LITERAL-SIGN] A number pattern matches exactly the values equal to it, sign included, in every
//! flavor and every memory mode. Each program asks every pattern about every value, alone and among all the
//! others, and Rust's own `==` on the same numbers says what it must answer.

use super::effect_execution::{assert_run, execute};

/// Both zeros, ordinary numbers, and the values where a dropped sign, a 32-bit word or a double would show.
const INTS: [&str; 17] = [
    "-1",
    "1",
    "0",
    "-0",
    "9",
    "-9",
    "-10",
    "10",
    "2147483648",
    "-2147483648",
    "-4294967296",
    "4294967296",
    "9007199254740993",
    "-9007199254740993",
    "-9223372036854775807",
    "9223372036854775807",
    "-9223372036854775808",
];
const FLOATS: [&str; 11] = [
    "-1.5",
    "1.5",
    "0.0",
    "-0.0",
    "0.1",
    "-0.1",
    "-2.0",
    "2.0",
    "123456789.125",
    "-123456789.125",
    "-0.30000000000000004",
];

/// How one flavor writes a function from a number to the index of the arm it takes, and a line of answers.
struct Spelling {
    extension: &'static str,
    memories: &'static [&'static str],
    /// Whether an arm after the first may start with a sign. Default reads that `-` as a subtraction from the
    /// arm above and refuses the program.
    signs_later_arms: bool,
    /// `NAME`, `TYPE` and `ARMS` are filled in; an arm fills in `PATTERN` and `INDEX`.
    function: &'static str,
    arm: &'static str,
    /// `NAME` and `VALUE` are filled in; the calls stand side by side inside `line`.
    call: &'static str,
    line: &'static str,
    float: &'static str,
    /// Wraps every line, for a flavor that needs an entry point.
    program: &'static str,
}

const EVERY_MEMORY: &[&str] = &["gc", "arc", "ownership"];

const SPELLINGS: [Spelling; 4] = [
    Spelling {
        extension: "osp",
        memories: EVERY_MEMORY,
        signs_later_arms: false,
        function: "fn NAME(n: TYPE) -> int = match n {\nARMS  _ => 0\n}\n",
        arm: "  PATTERN => INDEX\n",
        call: "${NAME(VALUE)} ",
        line: "print(\"CALLS\")\n",
        float: "float",
        program: "LINES",
    },
    Spelling {
        extension: "ospml",
        memories: EVERY_MEMORY,
        signs_later_arms: true,
        function: "NAME : TYPE -> int\nNAME n = match n\nARMS    _ => 0\n",
        arm: "    PATTERN => INDEX\n",
        call: "${NAME (VALUE)} ",
        line: "print \"CALLS\"\n",
        float: "float",
        program: "LINES",
    },
    Spelling {
        extension: "py",
        memories: EVERY_MEMORY,
        signs_later_arms: true,
        function:
            "def NAME(n: TYPE) -> int:\n    match n:\nARMS        case _:\n            return 0\n\n",
        arm: "        case PATTERN:\n            return INDEX\n",
        call: "{NAME(VALUE)} ",
        line: "print(f\"CALLS\")\n",
        float: "float",
        program: "LINES",
    },
    Spelling {
        extension: "dart",
        // Ownership refuses the flavor's own library, whatever the program.
        memories: &["gc", "arc"],
        signs_later_arms: true,
        function: "int NAME(TYPE n) => switch (n) { ARMS_ => 0 };\n",
        arm: "PATTERN => INDEX, ",
        call: "${NAME(VALUE)} ",
        line: "  print('CALLS');\n",
        float: "double",
        program: "void main() {\nLINES}\n",
    },
];

impl Spelling {
    /// A function whose arm number `i`, counted from one, is `patterns[i - 1]`.
    fn function(&self, name: &str, number: &str, patterns: &[&str]) -> String {
        let arms: String = (1..)
            .zip(patterns)
            .map(|(index, pattern): (usize, _)| {
                self.arm
                    .replace("PATTERN", pattern)
                    .replace("INDEX", &index.to_string())
            })
            .collect();
        self.function
            .replace("NAME", name)
            .replace("TYPE", number)
            .replace("ARMS", &arms)
    }

    /// Every function, then a line for each with its answer to every value.
    fn program(&self, number: &str, functions: &[Vec<&str>], values: &[&str]) -> String {
        let named = || {
            functions
                .iter()
                .enumerate()
                .map(|(i, patterns)| (format!("arm{i}"), patterns))
        };
        let defined: String = named()
            .map(|(name, patterns)| self.function(&name, number, patterns))
            .collect();
        let lines: String = named()
            .map(|(name, _)| {
                let calls: String = values
                    .iter()
                    .map(|value| self.call.replace("NAME", &name).replace("VALUE", value))
                    .collect();
                self.line.replace("CALLS", &calls)
            })
            .collect();
        defined + &self.program.replace("LINES", &lines)
    }
}

/// The first arm whose number equals each value, counted from one, or zero.
fn answers<N: PartialEq + std::str::FromStr>(functions: &[Vec<&str>], values: &[&str]) -> String {
    let number = |text: &str| text.parse::<N>().ok();
    let mut answers = String::new();
    for patterns in functions {
        for value in values {
            let arm = patterns
                .iter()
                .position(|pattern| number(pattern) == number(value));
            answers.push_str(&arm.map_or(0, |index| index + 1).to_string());
            answers.push(' ');
        }
        answers.push('\n');
    }
    answers
}

/// Each pattern alone, each negative one before the same digits unsigned, and all of them in both orders, so
/// no answer leans on the arm before it.
fn functions<'a>(numbers: &[&'a str]) -> Vec<Vec<&'a str>> {
    let alone = numbers.iter().map(|number| vec![*number]);
    let twins = numbers.iter().filter_map(|number| {
        let digits = number.strip_prefix('-')?;
        // The smallest `int` has no positive twin.
        (digits != "9223372036854775808").then(|| vec![*number, digits])
    });
    let reversed = numbers.iter().rev().copied().collect();
    alone
        .chain(twins)
        .chain([numbers.to_vec(), reversed])
        .collect()
}

fn check<N: PartialEq + std::str::FromStr>(
    kind: &str,
    numbers: &[&str],
    name: fn(&Spelling) -> &str,
) {
    for spelling in &SPELLINGS {
        let mut functions = functions(numbers);
        functions.retain(|arms| {
            spelling.signs_later_arms || arms.iter().skip(1).all(|arm| !arm.starts_with('-'))
        });
        assert!(
            functions.len() > numbers.len(),
            "{kind}: only lone patterns are left"
        );
        let expected = answers::<N>(&functions, numbers);
        let source = spelling.program(name(spelling), &functions, numbers);
        for memory in spelling.memories {
            let label = format!("signed_{kind}_{}_{memory}", spelling.extension);
            let result = execute(&label, spelling.extension, &source, memory);
            assert!(result.is_ok(), "{label}: {result:?}");
            let Ok(output) = result else { return };
            assert_run(&output, &expected, &label, memory);
        }
    }
}

#[test]
fn a_whole_number_pattern_matches_its_own_value_alone() {
    check::<i64>("int", &INTS, |_| "int");
}

#[test]
fn a_float_pattern_matches_its_own_value_alone() {
    check::<f64>("float", &FLOATS, |spelling| spelling.float);
}
