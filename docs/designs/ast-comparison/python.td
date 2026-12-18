# CPython 3.15.2 `ast` module, read from the running interpreter.
# Source: https://github.com/python/cpython/blob/main/Parser/Python.asdl (PSF License Version 2,
# Copyright (c) 2001 Python Software Foundation). Generated; do not edit.
typeDiagram

# Any Python constant: None, bool, int, float, complex, str, bytes or Ellipsis.
alias Constant = String

union mod {
  Module {
    body: List<stmt>
    type_ignores: List<type_ignore>
  }
  Interactive {
    body: List<stmt>
  }
  Expression {
    body: expr
  }
  FunctionType {
    argtypes: List<expr>
    returns: expr
  }
}

union stmt {
  FunctionDef {
    name: String
    args: arguments
    body: List<stmt>
    decorator_list: List<expr>
    returns: Option<expr>
    type_comment: Option<String>
    type_params: List<type_param>
  }
  AsyncFunctionDef {
    name: String
    args: arguments
    body: List<stmt>
    decorator_list: List<expr>
    returns: Option<expr>
    type_comment: Option<String>
    type_params: List<type_param>
  }
  ClassDef {
    name: String
    bases: List<expr>
    keywords: List<keyword>
    body: List<stmt>
    decorator_list: List<expr>
    type_params: List<type_param>
  }
  Return {
    value: Option<expr>
  }
  Delete {
    targets: List<expr>
  }
  Assign {
    targets: List<expr>
    value: expr
    type_comment: Option<String>
  }
  TypeAlias {
    name: expr
    type_params: List<type_param>
    value: expr
  }
  AugAssign {
    target: expr
    op: operator
    value: expr
  }
  AnnAssign {
    target: expr
    annotation: expr
    value: Option<expr>
    simple: Int
  }
  For {
    target: expr
    iter: expr
    body: List<stmt>
    orelse: List<stmt>
    type_comment: Option<String>
  }
  AsyncFor {
    target: expr
    iter: expr
    body: List<stmt>
    orelse: List<stmt>
    type_comment: Option<String>
  }
  While {
    test: expr
    body: List<stmt>
    orelse: List<stmt>
  }
  If {
    test: expr
    body: List<stmt>
    orelse: List<stmt>
  }
  With {
    items: List<withitem>
    body: List<stmt>
    type_comment: Option<String>
  }
  AsyncWith {
    items: List<withitem>
    body: List<stmt>
    type_comment: Option<String>
  }
  Match {
    subject: expr
    cases: List<match_case>
  }
  Raise {
    exc: Option<expr>
    cause: Option<expr>
  }
  Try {
    body: List<stmt>
    handlers: List<excepthandler>
    orelse: List<stmt>
    finalbody: List<stmt>
  }
  TryStar {
    body: List<stmt>
    handlers: List<excepthandler>
    orelse: List<stmt>
    finalbody: List<stmt>
  }
  Assert {
    test: expr
    msg: Option<expr>
  }
  Import {
    names: List<alias_>
    is_lazy: Option<Int>
  }
  ImportFrom {
    module: Option<String>
    names: List<alias_>
    level: Option<Int>
    is_lazy: Option<Int>
  }
  Global {
    names: List<String>
  }
  Nonlocal {
    names: List<String>
  }
  Expr {
    value: expr
  }
  Pass
  Break
  Continue
}

union expr {
  BoolOp {
    op: boolop
    values: List<expr>
  }
  NamedExpr {
    target: expr
    value: expr
  }
  BinOp {
    left: expr
    op: operator
    right: expr
  }
  UnaryOp {
    op: unaryop
    operand: expr
  }
  Lambda {
    args: arguments
    body: expr
  }
  IfExp {
    test: expr
    body: expr
    orelse: expr
  }
  Dict {
    keys: List<Option<expr>>
    values: List<expr>
  }
  Set {
    elts: List<expr>
  }
  ListComp {
    elt: expr
    generators: List<comprehension>
  }
  SetComp {
    elt: expr
    generators: List<comprehension>
  }
  DictComp {
    key: expr
    value: Option<expr>
    generators: List<comprehension>
  }
  GeneratorExp {
    elt: expr
    generators: List<comprehension>
  }
  Await {
    value: expr
  }
  Yield {
    value: Option<expr>
  }
  YieldFrom {
    value: expr
  }
  Compare {
    left: expr
    ops: List<cmpop>
    comparators: List<expr>
  }
  Call {
    func: expr
    args: List<expr>
    keywords: List<keyword>
  }
  FormattedValue {
    value: expr
    conversion: Int
    format_spec: Option<expr>
  }
  Interpolation {
    value: expr
    str: Constant
    conversion: Int
    format_spec: Option<expr>
  }
  JoinedStr {
    values: List<expr>
  }
  TemplateStr {
    values: List<expr>
  }
  Constant {
    value: Constant
    kind: Option<String>
  }
  Attribute {
    value: expr
    attr: String
    ctx: expr_context
  }
  Subscript {
    value: expr
    slice: expr
    ctx: expr_context
  }
  Starred {
    value: expr
    ctx: expr_context
  }
  Name {
    id: String
    ctx: expr_context
  }
  List {
    elts: List<expr>
    ctx: expr_context
  }
  Tuple {
    elts: List<expr>
    ctx: expr_context
  }
  Slice {
    lower: Option<expr>
    upper: Option<expr>
    step: Option<expr>
  }
}

union expr_context {
  Load
  Store
  Del
}

union boolop {
  And
  Or
}

union operator {
  Add
  Sub
  Mult
  MatMult
  Div
  Mod
  Pow
  LShift
  RShift
  BitOr
  BitXor
  BitAnd
  FloorDiv
}

union unaryop {
  Invert
  Not
  UAdd
  USub
}

union cmpop {
  Eq
  NotEq
  Lt
  LtE
  Gt
  GtE
  Is
  IsNot
  In
  NotIn
}

type comprehension {
  target: expr
  iter: expr
  ifs: List<expr>
  is_async: Int
}

union excepthandler {
  ExceptHandler {
    type_: Option<expr>
    name: Option<String>
    body: List<stmt>
  }
}

type arguments {
  posonlyargs: List<arg>
  args: List<arg>
  vararg: Option<arg>
  kwonlyargs: List<arg>
  kw_defaults: List<Option<expr>>
  kwarg: Option<arg>
  defaults: List<expr>
}

type arg {
  arg: String
  annotation: Option<expr>
  type_comment: Option<String>
}

type keyword {
  arg: Option<String>
  value: expr
}

type alias_ {
  name: String
  asname: Option<String>
}

type withitem {
  context_expr: expr
  optional_vars: Option<expr>
}

type match_case {
  pattern: pattern
  guard: Option<expr>
  body: List<stmt>
}

union pattern {
  MatchValue {
    value: expr
  }
  MatchSingleton {
    value: Constant
  }
  MatchSequence {
    patterns: List<pattern>
  }
  MatchMapping {
    keys: List<expr>
    patterns: List<pattern>
    rest: Option<String>
  }
  MatchClass {
    cls: expr
    patterns: List<pattern>
    kwd_attrs: List<String>
    kwd_patterns: List<pattern>
  }
  MatchStar {
    name: Option<String>
  }
  MatchAs {
    pattern: Option<pattern>
    name: Option<String>
  }
  MatchOr {
    patterns: List<pattern>
  }
}

union type_ignore {
  TypeIgnore {
    lineno: Int
    tag: String
  }
}

union type_param {
  TypeVar {
    name: String
    bound: Option<expr>
    default_value: Option<expr>
  }
  ParamSpec {
    name: String
    default_value: Option<expr>
  }
  TypeVarTuple {
    name: String
    default_value: Option<expr>
  }
}

type slice {
}
