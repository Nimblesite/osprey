//! The built-in source prelude: independent units of Osprey declarations a
//! program may use without declaring them. A unit attaches on demand — only
//! to a program that names one of its declarations — so a program that does
//! not is checked and compiled exactly as written. `json` implements
//! [BUILTIN-JSON-TYPED]; `signals` implements [STAGE-SIGNALS-STD]; `testing`
//! implements [TESTING-ARITH-POLICY]; `errors` implements [BUILTIN-LIST-GET].

use osprey_ast::{walk_program, AstVisitor, Expr, Pattern, Program, Stmt, TypeExpr};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const ARITH_FAULT: &str = include_str!("prelude/arith_fault.osp");
const ERRORS: &str = include_str!("prelude/errors.osp");
const DEADLINE: &str = include_str!("prelude/deadline.osp");
const GPU_BACKEND: &str = include_str!("prelude/gpu_backend.osp");
/// The built-ins that produce `Result<T, ArithFault>` ([ARITH-EFFECT-OPS]).
const CHECKED_ARITH: &[&str] = &["checkedAdd", "checkedSub", "checkedMul"];
/// The GPU combinators that return `Result<_, ArithFault> ! GpuBackend`
/// ([GPU-KERNEL-FAILURE]).
const GPU_COMBINATORS: &[&str] = &["gpuMap", "gpuFold", "gpuZipWith", "gpuScan", "gpuFilter"];
/// Built-ins whose runtime fault path constructs `ArithFault` ([ARITH-EFFECT-OPS]).
const FALLIBLE_ARITH_BUILTINS: &[&str] = &[
    "abs", "intDiv", "toInt8", "toInt16", "toInt32", "toUint8", "toUint16", "toUint32",
];
/// The sealed arithmetic effect whose handler (`try`/`attempt`) produces `ArithFault`.
const ARITH_EFFECT: &str = "Arith";
/// The built-in a list read is; `xs[i]` is its other spelling.
const LIST_GET: &str = "listGet";
/// The built-in stdin line reader; returns `Option<string>` ([BUILTIN-INPUT]).
const INPUT: &str = "input";
const JSON: &str = include_str!("prelude/json.osp");
const OPTION: &str = include_str!("prelude/option.osp");
const RESULT_OPTION: &str = include_str!("prelude/result_option.osp");
const SIGNALS: &str = include_str!("prelude/signals.osp");
const TESTING: &str = include_str!("prelude/testing.osp");
const TESTING_ARITH: &str = include_str!("prelude/testing_arith.osp");
const TESTING_GPU: &str = include_str!("prelude/testing_gpu.osp");
const TESTING_RESULT: &str = include_str!("prelude/testing_result.osp");
const TESTING_PORTS: &str = include_str!("prelude/testing_ports.osp");
const TESTING_SETUP: &str = include_str!("prelude/testing_setup.osp");

/// Prelude positions start here, past any assembled project, so no prelude
/// inference site shares a key with a source one and coverage can leave the
/// prelude's lines out of a program's report.
pub const PRELUDE_LINE_BASE: u32 = 1 << 24;

/// Each unit's rebased lines start one stride apart, so no unit shares a
/// line with another and every prelude line stays past every source line.
pub(crate) const PRELUDE_UNIT_STRIDE: u32 = 1 << 20;

/// Whether a source line belongs to the prelude rather than the program.
#[must_use]
pub fn is_prelude_line(line: u32) -> bool {
    line > PRELUDE_LINE_BASE
}

/// One parsed, rebased prelude unit and the names it declares.
struct Loaded {
    program: Program,
    names: Names,
}

fn loaded(source: &'static str, base: u32) -> Loaded {
    let mut program = osprey_syntax::parse_program(source).program;
    osprey_ast::span::offset_program(&mut program, base);
    Loaded {
        names: Names::declared(&program),
        program,
    }
}

/// Every unit, parsed once. Each source is a constant of this crate and a
/// unit test proves it parses clean, so the parse never reports errors here.
/// Each is rebased one stride past the last, so the units share no line.
struct Units {
    json: Loaded,
    signals: Loaded,
    testing: Loaded,
    testing_arith: Loaded,
    testing_gpu: Loaded,
    testing_ports: Loaded,
    testing_result: Loaded,
    testing_setup: Loaded,
    errors: Loaded,
    arith_fault: Loaded,
    option: Loaded,
    result_option: Loaded,
    deadline: Loaded,
    gpu_backend: Loaded,
}

fn units() -> &'static Units {
    static UNITS: OnceLock<Units> = OnceLock::new();
    let at = |source, n: u32| loaded(source, PRELUDE_LINE_BASE + n * PRELUDE_UNIT_STRIDE);
    UNITS.get_or_init(|| Units {
        json: at(JSON, 0),
        signals: at(SIGNALS, 1),
        testing: at(TESTING, 2),
        testing_gpu: at(TESTING_GPU, 3),
        testing_result: at(TESTING_RESULT, 4),
        errors: at(ERRORS, 5),
        testing_setup: at(TESTING_SETUP, 6),
        option: at(OPTION, 7),
        result_option: at(RESULT_OPTION, 8),
        deadline: at(DEADLINE, 9),
        arith_fault: at(ARITH_FAULT, 10),
        gpu_backend: at(GPU_BACKEND, 11),
        testing_ports: at(TESTING_PORTS, 12),
        testing_arith: at(TESTING_ARITH, 13),
    })
}

/// The program with the prelude units it needs in front of it. A unit
/// attaches when the program names one of its declarations and declares none
/// of its data names; `signals` is written against `json`, so it attaches
/// only beside it. A program that declares a prelude type, constructor or
/// effect keeps its own and gets none of that unit; one that declares a
/// prelude function name keeps its own function in place of that one.
/// `errors` attaches beside every list read, the units' own included.
/// Attaching is idempotent.
pub(crate) fn with_prelude(program: &Program) -> Cow<'_, Program> {
    if attached(program) {
        return Cow::Borrowed(program);
    }
    let own = Names::declared(program);
    let uses = Uses::of(program);
    let all = units();
    let (json, signals) = (&all.json, &all.signals);
    // `signals` is written against `json`'s declarations, so it attaches only
    // beside them: a program that declares json's data names gets no signals
    // unit either. [STAGE-SIGNALS-STD]
    let beside_json = own.data.is_disjoint(&json.names.data);
    let signals_wanted = beside_json && wanted(&signals.names, &own, &uses);
    let json_wanted = wanted(&json.names, &own, &uses) || signals_wanted;
    let beside_option = own.data.is_disjoint(&all.option.names.data);
    let discard_wanted = beside_option && wanted(&all.result_option.names, &own, &uses);
    let option_wanted = wanted(&all.option.names, &own, &uses)
        || discard_wanted
        || (beside_option && uses.names.contains(INPUT));
    let gpu_wanted = wanted(&all.testing_gpu.names, &own, &uses);
    let reads_list = json_wanted || gpu_wanted || uses.names.contains(LIST_GET);
    let want = |unit: &Loaded| wanted(&unit.names, &own, &uses);
    let testing_result_wanted = want(&all.testing_result);
    let testing_arith_wanted = want(&all.testing_arith);
    let gpu_combinators = GPU_COMBINATORS
        .iter()
        .any(|name| uses.names.contains(*name));
    let checked_arith = CHECKED_ARITH.iter().any(|name| uses.names.contains(*name))
        || uses.names.contains(ARITH_EFFECT);
    let arith_fault_wanted = checked_arith
        || want(&all.arith_fault)
        || (own.data.is_disjoint(&all.arith_fault.names.data)
            && (uses.fallible_arith
                || gpu_combinators
                || gpu_wanted
                || testing_result_wanted
                || testing_arith_wanted));
    let gpu_backend_wanted = want(&all.gpu_backend)
        || (own.data.is_disjoint(&all.gpu_backend.names.data) && (gpu_combinators || gpu_wanted));
    let units: Vec<&Loaded> = [
        (reads_list || want(&all.errors), &all.errors),
        (arith_fault_wanted, &all.arith_fault),
        (gpu_backend_wanted, &all.gpu_backend),
        (option_wanted, &all.option),
        (json_wanted, json),
        (signals_wanted, signals),
        (want(&all.testing), &all.testing),
        (testing_arith_wanted, &all.testing_arith),
        (gpu_wanted, &all.testing_gpu),
        (testing_result_wanted, &all.testing_result),
        (discard_wanted, &all.result_option),
        (want(&all.testing_setup), &all.testing_setup),
        (want(&all.testing_ports), &all.testing_ports),
        (want(&all.deadline), &all.deadline),
    ]
    .into_iter()
    .filter_map(|(want, unit)| want.then_some(unit))
    .collect();
    if units.is_empty() {
        return Cow::Borrowed(program);
    }
    Cow::Owned(attach(program, &units, &own))
}

/// Whether `unit` attaches: the program names one of its declarations — a
/// type, constructor, effect or public function it does not define itself —
/// and declares none of its data names.
fn wanted(unit: &Names, own: &Names, uses: &Uses) -> bool {
    own.data.is_disjoint(&unit.data)
        && uses.names.iter().any(|name| {
            unit.data.contains(name)
                || (unit.functions.contains(name)
                    && !own.functions.contains(name)
                    && !name.starts_with("__"))
        })
}

/// The program's constructions re-folded against every attached unit's
/// declared arities: the program was parsed without the prelude in view, so
/// its parser left every `JsonInt(1)` a call.
fn unit_arities(units: &[&Loaded]) -> BTreeMap<String, usize> {
    let mut arities = BTreeMap::new();
    for unit in units {
        arities.extend(osprey_ast::positional::declared_arities(
            &unit.program.statements,
        ));
    }
    arities
}

/// The units' statements in front of the program's, each prelude function the
/// program redeclares left out.
fn attach(program: &Program, units: &[&Loaded], own: &Names) -> Program {
    let statements = units
        .iter()
        .flat_map(|unit| &unit.program.statements)
        .filter(|statement| {
            function_name(statement).is_none_or(|name| !own.functions.contains(name))
        })
        .chain(&program.statements)
        .cloned()
        .collect();
    let mut attached = Program {
        statements,
        doc: program.doc.clone(),
    };
    osprey_ast::positional::fold_constructions(&mut attached, &unit_arities(units));
    attached
}

/// Whether a program already has the prelude in front of it: units go first,
/// so a first statement on a prelude line is the tell.
fn attached(program: &Program) -> bool {
    program
        .statements
        .first()
        .and_then(osprey_ast::stmt_meta::statement_position)
        .is_some_and(|position| is_prelude_line(position.line))
}

fn function_name(statement: &Stmt) -> Option<&str> {
    match statement {
        Stmt::Function { name, .. } => Some(name),
        _ => None,
    }
}

#[derive(Default)]
struct Names {
    /// Declared type, constructor and effect names.
    data: BTreeSet<String>,
    /// Declared function names.
    functions: BTreeSet<String>,
}

impl Names {
    fn declared(program: &Program) -> Self {
        let mut names = Self::default();
        walk_program(program, &mut names);
        names
    }
}

impl AstVisitor for Names {
    fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Type { name, variants, .. } => {
                let _ = self.data.insert(name.clone());
                self.data
                    .extend(variants.iter().map(|variant| variant.name.clone()));
            }
            Stmt::Function { name, .. } => {
                let _ = self.functions.insert(name.clone());
            }
            Stmt::Effect { name, .. } => {
                let _ = self.data.insert(name.clone());
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Uses {
    names: BTreeSet<String>,
    fallible_arith: bool,
}

impl Uses {
    fn of(program: &Program) -> Self {
        let mut uses = Self::default();
        walk_program(program, &mut uses);
        uses
    }

    fn record_type(&mut self, ty: &TypeExpr) {
        if !ty.name.is_empty() {
            let _ = self.names.insert(ty.name.clone());
        }
        for arg in &ty.generic_params {
            self.record_type(arg);
        }
        if let Some(elem) = &ty.array_element {
            self.record_type(elem);
        }
        for param in &ty.parameter_types {
            self.record_type(param);
        }
        if let Some(ret) = &ty.return_type {
            self.record_type(ret);
        }
    }

    fn record_type_text(&mut self, text: &str) {
        for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if !word.is_empty() {
                let _ = self.names.insert(word.to_owned());
            }
        }
    }

    fn record_pattern(&mut self, pattern: &Pattern) {
        let sub: &[Pattern] = match pattern {
            Pattern::Constructor {
                name, sub_patterns, ..
            } => {
                let _ = self.names.insert(name.clone());
                sub_patterns
            }
            Pattern::TypeAnnotated { ty, .. } => return self.record_type(ty),
            Pattern::Structural { fields, .. } => {
                for (_, pattern) in fields {
                    self.record_pattern(pattern);
                }
                return;
            }
            Pattern::List { elements, .. } | Pattern::Or(elements) => elements,
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Binding(_) => return,
        };
        for pattern in sub {
            self.record_pattern(pattern);
        }
    }
}

impl AstVisitor for Uses {
    fn statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Let { ty: Some(ty), .. } => self.record_type(ty),
            Stmt::Function {
                parameters,
                return_type,
                ..
            } => {
                parameters
                    .iter()
                    .filter_map(|p| p.ty.as_ref())
                    .chain(return_type)
                    .for_each(|ty| self.record_type(ty));
            }
            Stmt::Type {
                variants, alias, ..
            } => {
                if let Some(ty) = alias {
                    self.record_type(ty);
                }
                for variant in variants {
                    for field in &variant.fields {
                        self.record_type_text(&field.ty);
                    }
                }
            }
            _ => {}
        }
    }

    fn expression(&mut self, expression: &Expr) {
        match expression {
            Expr::Identifier(name) | Expr::TypeConstructor { name, .. } => {
                if FALLIBLE_ARITH_BUILTINS.contains(&name.as_str()) {
                    self.fallible_arith = true;
                }
                let _ = self.names.insert(name.clone());
            }
            Expr::Binary { op, .. } if matches!(op.as_str(), "+" | "-" | "*" | "/" | "%") => {
                self.fallible_arith = true;
            }
            Expr::Unary { op, .. } if op == "-" => {
                self.fallible_arith = true;
            }
            Expr::MethodCall { method, .. } if method == LIST_GET => {
                let _ = self.names.insert(method.clone());
            }
            Expr::Index { .. } => {
                let _ = self.names.insert(LIST_GET.to_owned());
            }
            Expr::Spawn {
                deadline: Some(_), ..
            } => {
                let _ = self
                    .names
                    .insert(crate::names::DEADLINE_EXCEEDED.to_owned());
            }
            Expr::Match { arms, .. } => {
                for arm in arms {
                    self.record_pattern(&arm.pattern);
                }
            }
            Expr::Lambda { parameters, .. } => {
                for param in parameters {
                    if let Some(ty) = &param.ty {
                        self.record_type(ty);
                    }
                }
            }
            // A perform, handler or mask names the effect declaration it uses,
            // whatever instantiation the mention carries.
            Expr::Perform { effect, .. }
            | Expr::Handler { effect, .. }
            | Expr::Mask { effect, .. } => {
                let _ = self
                    .names
                    .insert(osprey_ast::effect_name::base(effect).to_owned());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
