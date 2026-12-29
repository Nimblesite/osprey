//! Concrete syntax tree for the Dart flavor frontend.
use super::constants::Written;
use osprey_ast::Position;

#[derive(Debug, Clone)]
pub(super) struct DartFile {
    pub(super) decls: Vec<DartDecl>,
    /// Every class named by an `is`, `as` or `on` test in the file
    /// ([FLAVOR-DART-RUNTIME-TAG]).
    pub(super) tested_types: Vec<String>,
    /// The classes added for locals a kept closure writes
    /// ([FLAVOR-DART-LOCAL-SLOTS]).
    pub(super) slots: super::local_slots::SlotClasses,
}

#[derive(Debug, Clone)]
pub(super) enum DartDecl {
    Library {
        name: String,
        pos: Position,
    },
    Import {
        uri: String,
        alias: Option<String>,
        show: Vec<String>,
        pos: Position,
    },
    Export {
        uri: String,
        combinators: Vec<ExportCombinator>,
        conditional: bool,
    },
    Part {
        uri: String,
        pos: Position,
    },
    PartOf {
        owner: PartOwner,
        pos: Position,
    },
    Typedef {
        name: String,
        type_params: Vec<String>,
        target: DartType,
        /// A record type target's fields, positional ones named by slot
        /// ([FLAVOR-DART-RECORDS]).
        record: Option<Vec<(String, DartType)>>,
        pos: Position,
        start: usize,
    },
    Enum {
        name: String,
        variants: Vec<String>,
        methods: Vec<DartFn>,
        pos: Position,
        start: usize,
    },
    Class(DartClass),
    Function(DartFn),
    Var(DartVar),
    /// The members an extension's functions implement, for call resolution
    /// ([FLAVOR-DART-EXTENSIONS]); the functions are their own declarations.
    Extension(Vec<super::extensions::ExtensionMember>),
    /// A declaration the parser accepts but lowering does not support yet;
    /// lowering reports `construct` at `pos` ([FLAVOR-DART-CST]).
    Unlowered {
        construct: &'static str,
        pos: Position,
    },
}

#[derive(Debug, Clone)]
pub(super) enum PartOwner {
    Uri(String),
    Name(String),
}

#[derive(Debug, Clone)]
pub(super) enum ExportCombinator {
    Show(Vec<String>),
    Hide(Vec<String>),
}

#[derive(Debug, Clone)]
pub(super) struct DartClass {
    pub(super) is_sealed: bool,
    pub(super) is_abstract: bool,
    pub(super) name: String,
    pub(super) type_params: Vec<String>,
    pub(super) superclass: Option<DartType>,
    pub(super) mixins: Vec<DartType>,
    pub(super) interfaces: Vec<DartType>,
    /// `mixin Name on A, B`: the members are copied into the classes that
    /// `with` it, and `constraints` bound `this` inside them.
    pub(super) is_mixin: bool,
    pub(super) constraints: Vec<DartType>,
    pub(super) fields: Vec<DartField>,
    pub(super) constructors: Vec<DartCtor>,
    pub(super) methods: Vec<DartFn>,
    pub(super) pos: Position,
    pub(super) start: usize,
}

impl DartClass {
    pub(super) fn unnamed_constructor(&self) -> Option<&DartCtor> {
        self.constructors.iter().find(|ctor| ctor.named.is_none())
    }
}

#[derive(Debug, Clone)]
pub(super) struct DartField {
    pub(super) is_static: bool,
    pub(super) is_final: bool,
    /// Written `late`: its initializer waits for the first read
    /// ([FLAVOR-DART-LATE-MEMBERS]).
    pub(super) is_late: bool,
    pub(super) name: String,
    pub(super) ty: Option<DartType>,
    pub(super) init: Option<DartExpr>,
    pub(super) pos: Position,
}

#[derive(Debug, Clone)]
pub(super) struct DartCtor {
    pub(super) named: Option<String>,
    pub(super) is_factory: bool,
    pub(super) params: Vec<DartParam>,
    pub(super) body: Option<DartFnBody>,
    pub(super) initializers: Vec<DartExpr>,
    pub(super) redirect: Option<(DartType, Option<String>)>,
    pub(super) pos: Position,
}

#[derive(Debug, Clone)]
pub(super) struct DartFn {
    pub(super) is_static: bool,
    pub(super) is_getter: bool,
    pub(super) is_setter: bool,
    pub(super) name: String,
    pub(super) type_params: Vec<String>,
    pub(super) params: Vec<DartParam>,
    pub(super) return_type: Option<DartType>,
    pub(super) body: Option<DartFnBody>,
    pub(super) receiver_tests: Vec<DartType>,
    pub(super) pos: Position,
    pub(super) start: usize,
}

#[derive(Debug, Clone)]
pub(super) enum DartFnBody {
    Expr(DartExpr),
    Block(Vec<DartStmt>, Position),
}

#[derive(Debug, Clone)]
pub(super) struct DartParam {
    pub(super) name: String,
    pub(super) ty: Option<DartType>,
    pub(super) is_named: bool,
    pub(super) is_optional: bool,
    pub(super) formal: ParamFormal,
    pub(super) default: Option<DartExpr>,
}

/// Whether a constructor parameter is plain, `this.name` or `super.name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ParamFormal {
    Plain,
    /// `this.name` initializes the field `name`.
    This,
    /// `super.name` passes its argument to the superclass constructor.
    Super,
}

impl DartParam {
    pub(super) fn initializes_field(&self) -> bool {
        self.formal == ParamFormal::This
    }

    /// A private named initializing formal binds a private field using a public label.
    pub(super) fn argument_label(&self) -> &str {
        if self.is_named && self.initializes_field() {
            let name = super::private_names::written(&self.name);
            name.strip_prefix('_').unwrap_or(name)
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct DartVar {
    pub(super) name: String,
    pub(super) ty: Option<DartType>,
    /// `None` for a `late` or otherwise unassigned non-nullable local, which
    /// binds at its first assignment.
    pub(super) init: Option<DartExpr>,
    /// Written `late` in a body: a read of it before it has a value throws, and
    /// its initializer waits for the first read ([FLAVOR-DART-LATE-LOCALS]).
    pub(super) late: bool,
    pub(super) pos: Position,
    pub(super) start: usize,
}

#[derive(Debug, Clone)]
pub(super) enum DartType {
    Named {
        name: String,
        args: Vec<DartType>,
        pos: Position,
    },
    Function {
        params: Vec<DartType>,
        ret: Box<DartType>,
        pos: Position,
    },
    /// `T?` ([FLAVOR-DART-NULLABLE]).
    Nullable(Box<DartType>),
}

impl DartType {
    /// `T` for `T?`, else the type itself.
    pub(super) fn non_nullable(&self) -> &Self {
        match self {
            Self::Nullable(inner) => inner,
            other => other,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum DartStmt {
    Vars(Vec<DartVar>),
    ForIn(DartForIn),
    Assert {
        condition: DartExpr,
        message: Option<DartExpr>,
        pos: Position,
    },
    Return(Option<DartExpr>, Position),
    If {
        cond: DartExpr,
        then_branch: Vec<DartStmt>,
        else_branch: Option<Vec<DartStmt>>,
        pos: Position,
    },
    Switch {
        scrutinee: DartExpr,
        cases: Vec<DartSwitchCase>,
        pos: Position,
    },
    Assign {
        name: String,
        op: Option<String>,
        value: DartExpr,
        pos: Position,
    },
    Expr(DartExpr, Position),
    /// `target.member = value`, `target[index] = value` and their compound forms.
    MemberAssign {
        target: DartExpr,
        op: Option<String>,
        value: DartExpr,
        pos: Position,
    },
    /// `{ … }` nested in a body.
    Block(Vec<DartStmt>, Position),
    /// `while`, `do`-`while` or C-style `for` ([FLAVOR-DART-IMPERATIVE]).
    Loop(DartLoop),
    /// An unlabeled `break;`.
    Break(Position),
    /// An unlabeled `continue;`.
    Continue(Position),
    /// `try` with its `catch` clauses and `finally` ([FLAVOR-DART-THROW]).
    Try(DartTry),
    /// `rethrow;`: throws again what the innermost enclosing `catch` caught.
    Rethrow(Position),
    /// A statement the parser accepts but lowering does not support yet;
    /// lowering reports `construct` at `pos` ([FLAVOR-DART-CST]).
    Unlowered {
        construct: &'static str,
        pos: Position,
    },
}

#[derive(Debug, Clone)]
pub(super) struct DartForIn {
    pub(super) variable: DartParam,
    pub(super) iterable: DartExpr,
    /// `for (final (i, x) in xs.indexed)`: the index binder; `iterable` is
    /// then `xs` and `variable` is `x` ([FLAVOR-DART-FOR-INDEXED]).
    pub(super) index: Option<Box<DartParam>>,
    pub(super) body: Vec<DartStmt>,
    pub(super) pos: Position,
}

impl DartStmt {
    /// The statements nested directly in this one: branches, loop and `try`
    /// bodies, `catch` and `finally` clauses, and `switch` cases.
    pub(super) fn nested_statements(&self) -> Vec<&DartStmt> {
        match self {
            DartStmt::If {
                then_branch,
                else_branch,
                ..
            } => then_branch
                .iter()
                .chain(else_branch.iter().flatten())
                .collect(),
            DartStmt::Block(stmts, _) => stmts.iter().collect(),
            DartStmt::ForIn(each) => each.body.iter().collect(),
            DartStmt::Loop(lp) => lp.init.iter().chain(&lp.body).collect(),
            DartStmt::Try(t) => t
                .body
                .iter()
                .chain(t.catches.iter().flat_map(|c| &c.body))
                .chain(t.finally.iter().flatten())
                .collect(),
            DartStmt::Switch { cases, .. } => cases.iter().flat_map(|c| &c.body).collect(),
            _ => Vec::new(),
        }
    }
}

/// `while (condition) body`, `do body while (condition);` or
/// `for (init; condition; updates) body`.
#[derive(Debug, Clone)]
pub(super) struct DartLoop {
    pub(super) init: Vec<DartStmt>,
    pub(super) condition: Option<DartExpr>,
    pub(super) updates: Vec<DartExpr>,
    pub(super) body: Vec<DartStmt>,
    /// `do`-`while`: the body runs before the first test.
    pub(super) test_after: bool,
    pub(super) pos: Position,
}

/// `try { body } on T catch (e, s) { … } finally { … }`.
#[derive(Debug, Clone)]
pub(super) struct DartTry {
    pub(super) body: Vec<DartStmt>,
    pub(super) catches: Vec<DartCatch>,
    pub(super) finally: Option<Vec<DartStmt>>,
    pub(super) pos: Position,
}

/// One `on T catch (e, s) { … }` clause; each part but the body is optional.
#[derive(Debug, Clone)]
pub(super) struct DartCatch {
    pub(super) on: Option<DartType>,
    pub(super) exception: Option<String>,
    pub(super) stack: Option<String>,
    pub(super) body: Vec<DartStmt>,
    pub(super) pos: Position,
}

/// `init; condition; updates` header of a C-style `for` loop or collection `for`.
#[derive(Debug, Clone)]
pub(super) struct DartForParts {
    pub(super) init: Option<Box<DartStmt>>,
    pub(super) condition: Option<Box<DartExpr>>,
    pub(super) updates: Vec<DartExpr>,
}

#[derive(Debug, Clone)]
pub(super) struct DartSwitchCase {
    pub(super) pattern: DartPattern,
    pub(super) body: Vec<DartStmt>,
}

#[derive(Debug, Clone)]
pub(super) enum DartPattern {
    Wildcard,
    Binding(String),
    TypedBinding {
        name: String,
        ty: DartType,
        pos: Position,
    },
    Record(Vec<DartPattern>),
    Literal(DartExpr),
    Or(Vec<DartPattern>),
    Variant {
        name: String,
        fields: Vec<(String, String)>,
    },
    Qualified(String, String),
    /// A pattern the parser accepts but lowering does not support yet.
    Unlowered {
        construct: &'static str,
        pos: Position,
    },
}

#[derive(Debug, Clone)]
pub(super) struct DartSwitchArm {
    pub(super) pattern: DartPattern,
    pub(super) guard: Option<DartExpr>,
    pub(super) body: DartExpr,
}

#[derive(Debug, Clone)]
pub(super) struct DartArg {
    pub(super) name: Option<String>,
    pub(super) value: DartExpr,
}

#[derive(Debug, Clone)]
pub(super) enum DartExpr {
    ConstructorTearOff {
        target: Box<DartExpr>,
        pos: Position,
    },
    /// `f<T>` written as a value without a call: a generic function
    /// instantiated, or a generic type literal ([FLAVOR-DART-INSTANTIATION]).
    Instantiation {
        target: Box<DartExpr>,
        pos: Position,
    },
    DotShorthand {
        member: String,
        pos: Position,
    },
    Int(i64),
    Float(f64),
    Bool(bool),
    Null,
    Throw(Box<DartExpr>),
    Str(String),
    Interpolated(Vec<DartInterpPart>),
    Ident(String),
    List(Vec<DartExpr>, Written, Option<DartType>),
    Record(Vec<DartExpr>),
    /// `(a: 1, b: 2)`: a record with labelled fields, positional ones named
    /// by slot ([FLAVOR-DART-RECORDS]).
    NamedRecord(Vec<(String, DartExpr)>),
    Spread {
        value: Box<DartExpr>,
        null_aware: bool,
        pos: Position,
    },
    CollectionIf {
        condition: Box<DartExpr>,
        then_item: Box<DartExpr>,
        else_item: Option<Box<DartExpr>>,
        pos: Position,
    },
    CollectionFor {
        variable: Box<DartParam>,
        iterable: Box<DartExpr>,
        item: Box<DartExpr>,
        pos: Position,
    },
    CollectionForLoop {
        parts: Box<DartForParts>,
        item: Box<DartExpr>,
        pos: Position,
    },
    /// `{k: v, …}`, with its written `Map<K, V>` type when the literal names
    /// `<K, V>`.
    Map(Vec<(DartExpr, DartExpr)>, Written, Option<DartType>),
    /// A map literal with control-flow elements ([FLAVOR-DART-MAP-ELEMENTS]).
    MapElements(Vec<DartExpr>, Written, Option<DartType>),
    /// One `key: value` element of a map literal.
    MapEntry {
        key: Box<DartExpr>,
        value: Box<DartExpr>,
    },
    Unary {
        op: String,
        operand: Box<DartExpr>,
    },
    Binary {
        op: String,
        left: Box<DartExpr>,
        right: Box<DartExpr>,
        pos: Position,
    },
    Ternary {
        cond: Box<DartExpr>,
        then_expr: Box<DartExpr>,
        else_expr: Box<DartExpr>,
    },
    Field {
        target: Box<DartExpr>,
        field: String,
    },
    /// `e.runtimeType`, positioned for its diagnostic
    /// ([FLAVOR-DART-RUNTIME-TYPE]).
    RuntimeType {
        target: Box<DartExpr>,
        pos: Position,
    },
    /// `e as T`.
    Cast {
        expr: Box<DartExpr>,
        ty: DartType,
        pos: Position,
    },
    /// `e is T` / `e is! T`.
    Is {
        expr: Box<DartExpr>,
        ty: DartType,
        negated: bool,
        pos: Position,
    },
    /// An expression the parser accepts but lowering does not support yet.
    Unlowered {
        construct: &'static str,
        pos: Position,
    },
    /// `e!`: `e`'s value, or Dart's uncaught null-check error on `null`
    /// ([FLAVOR-DART-NULL-CHECK]).
    NullCheck(Box<DartExpr>, Position),
    /// `target?.rest`: `rest` is the remaining member chain applied to
    /// `binder`, short-circuiting to `null` ([FLAVOR-DART-NULLABLE]).
    NullAware {
        target: Box<DartExpr>,
        binder: String,
        rest: Box<DartExpr>,
    },
    Index {
        target: Box<DartExpr>,
        index: Box<DartExpr>,
        pos: Position,
    },
    Call {
        callee: Box<DartExpr>,
        type_args: Vec<DartType>,
        args: Vec<DartArg>,
        pos: Position,
    },
    Lambda {
        params: Vec<DartParam>,
        body: Box<DartFnBody>,
        pos: Position,
    },
    SwitchExpr {
        scrutinee: Box<DartExpr>,
        arms: Vec<DartSwitchArm>,
        pos: Position,
    },
    Cascade {
        target: Box<DartExpr>,
        section: Box<DartExpr>,
        pos: Position,
    },
    CascadeReceiver(Position),
    /// `target = value` or `target op= value` used as an expression; `++x`
    /// and `x++` are `x += 1` (lowering rejects either as a value for now).
    Assign {
        target: Box<DartExpr>,
        op: Option<String>,
        value: Box<DartExpr>,
        postfix: bool,
        pos: Position,
    },
}

#[derive(Debug, Clone)]
pub(super) enum DartInterpPart {
    Text(String),
    Expr(DartExpr),
}
