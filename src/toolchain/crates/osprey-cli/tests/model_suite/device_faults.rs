//! A kernel that faults on a device gives the fault the host gives: the one of
//! the lowest failing lane. [GPU-DEVICE-FAULT]
//!
//! The same program runs its kernels on the host and through a driver that has
//! no GPU (`cpu_opencl_driver.c`): it builds the device code the compiler made
//! and runs the lanes in a scattered order on four threads. Both runs are
//! compared with a model that works out each lane from the lowest on.
use crate::bounded_program::run_within_budget;
use crate::dice::Dice;
use crate::fault::Fault;
use crate::integers::{Operator, INT, LETTER, OPERATORS};
use std::path::{Path, PathBuf};
use std::process::Command;

enum Tree {
    Number(i128),
    /// The lane's elements of the two buffers.
    Element(usize),
    /// One of two numbers the kernel captured.
    Captured(usize),
    /// What a `let` at the top of the kernel holds.
    Held(usize),
    Operator(Operator, Box<Tree>, Box<Tree>),
    Negated(Box<Tree>),
    /// Handed to a helper that adds one, checked.
    Added(Box<Tree>),
    /// `if a < b { c } else { d }`.
    Chosen(Box<[Tree; 4]>),
    /// `gpuGet(xs, index) ?: other`, a read of any lane.
    Read(Box<Tree>, Box<Tree>),
}

/// The bindings at the top, each of which may use the ones before it.
struct Kernel {
    held: Vec<Tree>,
    answer: Tree,
    /// Its two buffers. A kernel over one buffer never reads the second.
    lanes: [Vec<i128>; 2],
    captured: [i128; 2],
    zipped: bool,
}

const NUMBERS: &[i128] = &[0, 1, -1, 2, 3, 7, 100, INT.most, INT.least, 3_037_000_500];
const LANES: &[usize] = &[1, 2, 9, 40, 300];

/// The nodes a tree may use: how many `let`s are above it, and one buffer or two.
#[derive(Clone, Copy)]
struct Reach {
    held: usize,
    zipped: bool,
}

fn tree(dice: &mut Dice, reach: Reach, depth: usize) -> Tree {
    if depth == 0 {
        return match dice.roll(8) {
            0..=2 => Tree::Element(if reach.zipped { dice.roll(2) } else { 0 }),
            3 | 4 => Tree::Captured(dice.roll(2)),
            5 | 6 if reach.held > 0 => Tree::Held(dice.roll(reach.held)),
            _ => Tree::Number(dice.pick(NUMBERS, 0)),
        };
    }
    let below = |dice: &mut Dice| tree(dice, reach, depth - 1);
    let boxed = |dice: &mut Dice| Box::new(tree(dice, reach, depth - 1));
    match dice.roll(10) {
        0..=4 => {
            let operator = dice.pick(OPERATORS, Operator::Add);
            Tree::Operator(operator, boxed(dice), boxed(dice))
        }
        5 => Tree::Negated(boxed(dice)),
        6 => Tree::Added(boxed(dice)),
        7 => Tree::Read(boxed(dice), boxed(dice)),
        8 => Tree::Chosen(Box::new([
            below(dice),
            below(dice),
            below(dice),
            below(dice),
        ])),
        _ => below(dice),
    }
}

fn kernel(dice: &mut Dice) -> Kernel {
    let zipped = dice.roll(2) == 0;
    let lanes = dice.pick(LANES, 9);
    let bindings = dice.roll(3);
    // Most lanes hold small numbers, so that a fault is often far from the first.
    let mut buffer = || -> Vec<i128> {
        (0..lanes)
            .map(|_| match dice.roll(24) {
                0 => dice.pick(NUMBERS, 0),
                1 => 0,
                2 => INT.most,
                _ => i128::try_from(dice.roll(20)).unwrap_or(0) + 1,
            })
            .collect()
    };
    let lanes = [buffer(), buffer()];
    let held = (0..bindings)
        .map(|held| tree(dice, Reach { held, zipped }, 1))
        .collect();
    let reach = Reach {
        held: bindings,
        zipped,
    };
    Kernel {
        held,
        answer: tree(dice, reach, 3),
        lanes,
        captured: [dice.pick(NUMBERS, 0), dice.pick(NUMBERS, 0)],
        zipped,
    }
}

impl Kernel {
    fn lane(&self, lane: usize) -> Result<i128, Fault> {
        let mut held = Vec::new();
        for binding in &self.held {
            let number = self.answer_of(binding, lane, &held)?;
            held.push(number);
        }
        self.answer_of(&self.answer, lane, &held)
    }

    fn each_lane(&self) -> impl Iterator<Item = Result<i128, Fault>> + '_ {
        (0..self.lanes[0].len()).map(|lane| self.lane(lane))
    }

    /// Every lane's answer, or the fault of the lowest lane that has none.
    fn answers(&self) -> Result<Vec<i128>, Fault> {
        self.each_lane().collect()
    }

    /// Whether a later lane fails with another fault than the lowest one does.
    fn faults_differ(&self) -> bool {
        let first = self.answers().err().map(Fault::letter);
        self.each_lane()
            .filter_map(Result::err)
            .any(|fault| Some(fault.letter()) != first)
    }

    fn element(&self, buffer: usize, lane: usize) -> i128 {
        let buffer = self.lanes.get(buffer).and_then(|lanes| lanes.get(lane));
        buffer.copied().unwrap_or(0)
    }

    fn answer_of(&self, tree: &Tree, lane: usize, held: &[i128]) -> Result<i128, Fault> {
        let answer = |tree: &Tree| self.answer_of(tree, lane, held);
        match tree {
            Tree::Number(number) => Ok(*number),
            Tree::Element(at) => Ok(self.element(*at, lane)),
            Tree::Captured(at) => Ok(self.captured.get(*at).copied().unwrap_or(0)),
            Tree::Held(at) => Ok(held.get(*at).copied().unwrap_or(0)),
            Tree::Operator(operator, left, right) => {
                let (left, right) = (answer(left)?, answer(right)?);
                operator.answer(INT, left, right)
            }
            Tree::Negated(inner) => INT.fitted(-answer(inner)?),
            Tree::Added(inner) => INT.fitted(answer(inner)? + 1),
            Tree::Chosen(parts) => {
                let [a, b, yes, no] = parts.as_ref();
                let less = answer(a)? < answer(b)?;
                answer(if less { yes } else { no })
            }
            Tree::Read(index, other) => {
                let index = usize::try_from(answer(index)?).ok();
                let found = index.and_then(|index| self.lanes[0].get(index));
                found.map_or_else(|| answer(other), |number| Ok(*number))
            }
        }
    }

    fn line(&self) -> String {
        self.answers().map_or_else(
            |fault| fault.letter().to_owned(),
            |numbers| {
                numbers.iter().fold(String::new(), |line, number| {
                    line + &number.to_string() + " "
                })
            },
        )
    }

    fn code(&self, at: usize) -> String {
        let mut body = String::new();
        for (at, binding) in self.held.iter().enumerate() {
            body = format!("{body}  let t{at} = {}\n", written(binding));
        }
        let kernel = format!("{{\n{body}  {}\n }}", written(&self.answer));
        let launch = if self.zipped {
            format!("gpuZipWith(xs, ys, fn(x, y) => {kernel})")
        } else {
            format!("gpuMap(xs, fn(x) => {kernel})")
        };
        let [first, second] = &self.lanes;
        let [u, v] = self.captured;
        format!(
            "fn launch{at}(xs, ys, v: int, u: int) = shown({launch})\n\
             fn show{at}() = print(run({first:?}, {second:?}, fn(xs, ys) => launch{at}(xs, ys, {v}, {u})))\n\
             show{at}()\n"
        )
    }
}

fn written(tree: &Tree) -> String {
    match tree {
        // The checker works out constants and refuses one that overflows.
        Tree::Number(number) if number.abs() > 9 => format!("big({number})"),
        Tree::Number(number) => format!("({number})"),
        Tree::Element(at) => ["x", "y"].get(*at).copied().unwrap_or("x").to_owned(),
        Tree::Captured(at) => ["u", "v"].get(*at).copied().unwrap_or("u").to_owned(),
        Tree::Held(at) => format!("t{at}"),
        Tree::Operator(operator, left, right) => operator.written(&written(left), &written(right)),
        Tree::Negated(inner) => format!("(-{})", written(inner)),
        Tree::Added(inner) => format!("added({})", written(inner)),
        Tree::Chosen(parts) => {
            let [a, b, yes, no] = parts.each_ref().map(written);
            format!("(if {a} < {b} {{ {yes} }} else {{ {no} }})")
        }
        Tree::Read(index, other) => {
            format!("(gpuGet(xs, {}) ?: {})", written(index), written(other))
        }
    }
}

const HELPERS: &str = "fn big(k) = k\nfn added(k) = k + 1\n\
fn listed(b, i, n) -> string = if i >= n { \"\" } else { \"${gpuGet(b, i) ?: -7} ${listed(b, wrapAdd(i, 1), n)}\" }\n\
fn shown(mapped) = match mapped {\n Success { value } => listed(value, 0, gpuLength(value))\n Error { message } => letter(message)\n}\n\
fn run(first, second, work) = {\n handle GpuBackend { fail fault => \"backend ${fault.message}\" }\n match toGpu(first) {\n  Error { message } => message\n  Success { value } => {\n   let xs = value\n   match toGpu(second) {\n    Error { message } => message\n    Success { value } => work(xs, value)\n   }\n  }\n }\n}\n";

/// Builds the driver as the library the runtime loads, in a folder of its own.
fn driver() -> std::io::Result<PathBuf> {
    let folder = std::env::temp_dir().join(format!("osprey_driver_{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cpu_opencl_driver.c");
    let built = Command::new("cc")
        .args(["-Wall", "-Wextra", "-Werror", "-O1", "-shared", "-fPIC"])
        .arg(source)
        .arg("-o")
        .arg(folder.join("libOpenCL.so.1"))
        .args(["-ldl", "-lpthread"])
        .output()?;
    let log = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "the driver does not build: {log}");
    Ok(folder)
}

#[test]
fn a_device_gives_the_fault_of_the_lowest_failing_lane() -> std::io::Result<()> {
    let mut dice = Dice(0x8538_ECB5_BD45_6EA3);
    let kernels: Vec<Kernel> = (0..200).map(|_| kernel(&mut dice)).collect();
    let expected: Vec<String> = kernels.iter().map(Kernel::line).collect();
    for letter in ["O", "D", "R"] {
        let ends = expected.iter().filter(|line| *line == letter).count();
        assert!(ends > 4, "only {ends} kernels end with {letter}");
    }
    let differ = kernels.iter().filter(|kernel| kernel.faults_differ());
    let differ = differ.count();
    assert!(differ > 20, "only {differ} kernels fail in two ways");
    let codes = kernels
        .iter()
        .enumerate()
        .map(|(at, kernel)| kernel.code(at));
    let source = format!("{LETTER}{HELPERS}{}", codes.collect::<String>());
    let folder = driver()?;
    let path = folder.to_string_lossy().into_owned();
    for device in ["host", "opencl"] {
        let run = run_within_budget(
            &format!("device_faults_{device}"),
            &source,
            &["--run", "--no-warnings", "--memory=arc"],
            &[
                ("LD_LIBRARY_PATH", &path),
                ("OSPREY_TEST_KERNELS", &path),
                ("OSPREY_GPU", device),
                ("OSPREY_GPU_TRACE", "1"),
            ],
        )?;
        let printed: Vec<&str> = run.stdout.lines().collect();
        for (at, (printed, wanted)) in printed.iter().zip(&expected).enumerate() {
            assert_eq!(printed, wanted, "{device}, kernel {at}");
        }
        assert_eq!(run.code, Some(0), "{device}: {}", run.stderr);
        assert_eq!(printed.len(), kernels.len(), "{device}: {}", run.stderr);
        let launches = run.stderr.matches("(cpu): completed dispatch").count();
        let wanted = if device == "host" { 0 } else { kernels.len() };
        assert_eq!(launches, wanted, "{device}: {}", run.stderr);
    }
    std::fs::remove_dir_all(folder)
}
