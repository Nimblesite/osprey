# rustc 1.100.1 AST: compiler/rustc_ast/src/ast.rs at tag 1.100.1, read with syn.
# Source: https://github.com/rust-lang/rust/blob/1.100.1/compiler/rustc_ast/src/ast.rs
# (MIT OR Apache-2.0, Copyright (c) The Rust Project Developers). Node ids and cached
# token streams are left out; types defined outside ast.rs are opaque. Generated; do not edit.
typeDiagram

# A Rust type outside the AST (a function pointer, `()`).
alias Opaque = String

type Tuple2<T0, T1> {
  _0: T0
  _1: T1
}

type Tuple3<T0, T1, T2> {
  _0: T0
  _1: T1
  _2: T2
}

# Defined outside ast.rs; opaque here.
alias AttrId = String

# Defined outside ast.rs; opaque here.
alias ByteSymbol = String

# Defined outside ast.rs; opaque here.
alias CfgEntry = String

# Defined outside ast.rs; opaque here.
alias CommentKind = String

# Defined outside ast.rs; opaque here.
alias Cow = String

# Defined outside ast.rs; opaque here.
alias DelimSpan = String

# Defined outside ast.rs; opaque here.
alias Delimiter = String

# Defined outside ast.rs; opaque here.
alias FormatArgs = String

# Defined outside ast.rs; opaque here.
alias Ident = String

# Defined outside ast.rs; opaque here.
alias LocalExpnId = String

# Defined outside ast.rs; opaque here.
alias Movability = String

# Defined outside ast.rs; opaque here.
alias Mutability = String

# Defined outside ast.rs; opaque here.
alias NodeId = String

# Defined outside ast.rs; opaque here.
alias Pinnedness = String

# Defined outside ast.rs; opaque here.
alias Result = String

# Defined outside ast.rs; opaque here.
alias Span = String

# Defined outside ast.rs; opaque here.
alias Symbol = String

# Defined outside ast.rs; opaque here.
alias TokenLit = String

# Defined outside ast.rs; opaque here.
alias TokenStream = String

# Defined outside ast.rs; opaque here.
alias char = String

type Label {
  ident: Ident
}

type Lifetime {
  ident: Ident
}

type Path {
  span: Span
  segments: List<PathSegment>
}

type PathSegment {
  ident: Ident
  args: Option<GenericArgs>
}

union GenericArgs {
  AngleBracketed {
    _0: AngleBracketedArgs
  }
  Parenthesized {
    _0: ParenthesizedArgs
  }
  ParenthesizedElided {
    _0: Span
  }
}

union GenericArg {
  Lifetime {
    _0: Lifetime
  }
  Type {
    _0: Ty
  }
  Const {
    _0: AnonConst
  }
}

type AngleBracketedArgs {
  span: Span
  args: List<AngleBracketedArg>
}

union AngleBracketedArg {
  Arg {
    _0: GenericArg
  }
  Constraint {
    _0: AssocItemConstraint
  }
}

type ParenthesizedArgs {
  span: Span
  inputs: List<Param>
  inputs_span: Span
  output: FnRetTy
}

type TraitBoundModifiers {
  constness: BoundConstness
  asyncness: BoundAsyncness
  polarity: BoundPolarity
}

union GenericBound {
  Trait {
    _0: PolyTraitRef
  }
  Outlives {
    _0: Lifetime
  }
  Use {
    _0: List<PreciseCapturingArg>
    _1: Span
  }
}

alias GenericBounds = List<GenericBound>

union GenericParamKind {
  Lifetime
  Type {
    default: Option<Ty>
  }
  Const {
    ty: Ty
    span: Span
    default: Option<AnonConst>
  }
}

type GenericParam {
  ident: Ident
  attrs: AttrVec
  bounds: GenericBounds
  is_placeholder: Bool
  kind: GenericParamKind
  colon_span: Option<Span>
}

type Generics {
  params: List<GenericParam>
  where_clause: WhereClause
  span: Span
}

type WhereClause {
  has_where_token: Bool
  predicates: List<WherePredicate>
  span: Span
}

type WherePredicate {
  attrs: AttrVec
  kind: WherePredicateKind
  span: Span
  is_placeholder: Bool
}

union WherePredicateKind {
  BoundPredicate {
    _0: WhereBoundPredicate
  }
  RegionPredicate {
    _0: WhereRegionPredicate
  }
}

type WhereBoundPredicate {
  bound_generic_params: List<GenericParam>
  bounded_ty: Ty
  bounds: GenericBounds
}

type WhereRegionPredicate {
  lifetime: Lifetime
  bounds: GenericBounds
}

type Crate {
  attrs: AttrVec
  items: List<Item<ItemKind>>
  spans: ModSpans
  is_placeholder: Bool
}

type Block {
  stmts: List<Stmt>
  rules: BlockCheckMode
  span: Span
}

type Pat {
  kind: PatKind
  span: Span
}

type PatField {
  ident: Ident
  pat: Pat
  is_shorthand: Bool
  attrs: AttrVec
  span: Span
  is_placeholder: Bool
}

union ByRef {
  Yes {
    _0: Pinnedness
    _1: Mutability
  }
  No
}

type BindingMode {
  _0: ByRef
  _1: Mutability
}

union RangeEnd {
  Included {
    _0: RangeSyntax
  }
  Excluded
}

union RangeSyntax {
  DotDotDot
  DotDotEq
}

union PatKind {
  Missing
  Wild
  Ident {
    _0: BindingMode
    _1: Ident
    _2: Option<Pat>
  }
  Struct {
    _0: Option<QSelf>
    _1: Path
    _2: List<PatField>
    _3: PatFieldsRest
  }
  TupleStruct {
    _0: Option<QSelf>
    _1: Path
    _2: List<Pat>
  }
  Or {
    _0: List<Pat>
  }
  Path {
    _0: Option<QSelf>
    _1: Path
  }
  Tuple {
    _0: List<Pat>
  }
  Deref {
    _0: Pat
  }
  Ref {
    _0: Pat
    _1: Pinnedness
    _2: Mutability
  }
  Expr {
    _0: Expr
  }
  Range {
    _0: Option<Expr>
    _1: Option<Expr>
    _2: Spanned<RangeEnd>
  }
  Slice {
    _0: List<Pat>
  }
  Rest
  Never
  Guard {
    _0: Pat
    _1: Guard
  }
  Paren {
    _0: Pat
  }
  MacCall {
    _0: MacCall
  }
  Err {
    _0: ErrorGuaranteed
  }
}

union PatFieldsRest {
  Rest {
    _0: Span
  }
  Recovered {
    _0: ErrorGuaranteed
  }
  None
}

union BorrowKind {
  Ref
  Raw
  Pin
}

union BinOpKind {
  Add
  Sub
  Mul
  Div
  Rem
  And
  Or
  BitXor
  BitAnd
  BitOr
  Shl
  Shr
  Eq
  Lt
  Le
  Ne
  Ge
  Gt
}

alias BinOp = Spanned<BinOpKind>

union AssignOpKind {
  AddAssign
  SubAssign
  MulAssign
  DivAssign
  RemAssign
  BitXorAssign
  BitAndAssign
  BitOrAssign
  ShlAssign
  ShrAssign
}

alias AssignOp = Spanned<AssignOpKind>

union UnOp {
  Deref
  Not
  Neg
}

type Stmt {
  kind: StmtKind
  span: Span
}

union StmtKind {
  Let {
    _0: Local
  }
  Item {
    _0: Item<ItemKind>
  }
  Expr {
    _0: Expr
  }
  Semi {
    _0: Expr
  }
  Empty
  MacCall {
    _0: MacCallStmt
  }
}

type MacCallStmt {
  mac: MacCall
  style: MacStmtStyle
  attrs: AttrVec
}

union MacStmtStyle {
  Semicolon
  Braces
  NoBraces
}

type Local {
  super_: Option<Span>
  pat: Pat
  ty: Option<Ty>
  kind: LocalKind
  span: Span
  colon_sp: Option<Span>
  attrs: AttrVec
}

union LocalKind {
  Decl
  Init {
    _0: Expr
  }
  InitElse {
    _0: Expr
    _1: Block
  }
}

type Arm {
  attrs: AttrVec
  pat: Pat
  guard: Option<Guard>
  body: Option<Expr>
  span: Span
  is_placeholder: Bool
}

type ExprField {
  attrs: AttrVec
  span: Span
  ident: Ident
  expr: Expr
  is_shorthand: Bool
  is_placeholder: Bool
}

union BlockCheckMode {
  Default
  Unsafe {
    _0: UnsafeSource
  }
}

union UnsafeSource {
  CompilerGenerated
  UserProvided
}

type AnonConst {
  value: Expr
}

type Expr {
  kind: ExprKind
  span: Span
  attrs: AttrVec
}

type ForLoop {
  pat: Pat
  iter: Expr
  body: Block
  label: Option<Label>
  kind: ForLoopKind
}

type Closure {
  binder: ClosureBinder
  capture_clause: CaptureBy
  constness: Const
  coroutine_marker: Option<CoroutineMarker>
  movability: Movability
  fn_decl: FnDecl
  body: Expr
  fn_decl_span: Span
  fn_arg_span: Span
}

union RangeLimits {
  HalfOpen
  Closed
}

type MethodCall {
  seg: PathSegment
  receiver: Expr
  args: List<Expr>
  span: Span
}

union StructRest {
  Base {
    _0: Expr
  }
  Rest {
    _0: Span
  }
  None
  NoneWithError {
    _0: ErrorGuaranteed
  }
}

type StructExpr {
  qself: Option<QSelf>
  path: Path
  fields: List<ExprField>
  rest: StructRest
}

union ExprKind {
  Array {
    _0: List<Expr>
  }
  ConstBlock {
    _0: AnonConst
  }
  Call {
    _0: Expr
    _1: List<Expr>
  }
  MethodCall {
    _0: MethodCall
  }
  Tup {
    _0: List<Expr>
  }
  Binary {
    _0: BinOp
    _1: Expr
    _2: Expr
  }
  Unary {
    _0: UnOp
    _1: Expr
  }
  Move {
    _0: Expr
    _1: Span
  }
  Lit {
    _0: TokenLit
  }
  Cast {
    _0: Expr
    _1: Ty
  }
  Type {
    _0: Expr
    _1: Ty
  }
  Let {
    _0: Pat
    _1: Expr
    _2: Span
    _3: Recovered
  }
  If {
    _0: Expr
    _1: Block
    _2: Option<Expr>
  }
  While {
    _0: Expr
    _1: Block
    _2: Option<Label>
  }
  ForLoop {
    _0: ForLoop
  }
  Loop {
    _0: Block
    _1: Option<Label>
    _2: Span
  }
  Match {
    _0: Expr
    _1: List<Arm>
    _2: MatchKind
  }
  Closure {
    _0: Closure
  }
  Block {
    _0: Block
    _1: Option<Label>
  }
  Gen {
    _0: CaptureBy
    _1: Block
    _2: CoroutineKind
    _3: Span
  }
  Await {
    _0: Expr
    _1: Span
  }
  Use {
    _0: Expr
    _1: Span
  }
  TryBlock {
    _0: Block
    _1: Option<Ty>
  }
  Assign {
    _0: Expr
    _1: Expr
    _2: Span
  }
  AssignOp {
    _0: AssignOp
    _1: Expr
    _2: Expr
  }
  Field {
    _0: Expr
    _1: Ident
  }
  Index {
    _0: Expr
    _1: Expr
    _2: Span
  }
  Range {
    _0: Option<Expr>
    _1: Option<Expr>
    _2: RangeLimits
  }
  Underscore
  Path {
    _0: Option<QSelf>
    _1: Path
  }
  AddrOf {
    _0: BorrowKind
    _1: Mutability
    _2: Expr
  }
  Break {
    _0: Option<Label>
    _1: Option<Expr>
  }
  Continue {
    _0: Option<Label>
  }
  Ret {
    _0: Option<Expr>
  }
  InlineAsm {
    _0: InlineAsm
  }
  OffsetOf {
    _0: Ty
    _1: List<Ident>
  }
  MacCall {
    _0: MacCall
  }
  Struct {
    _0: StructExpr
  }
  Repeat {
    _0: Expr
    _1: AnonConst
  }
  Paren {
    _0: Expr
  }
  Try {
    _0: Expr
  }
  Yield {
    _0: YieldKind
  }
  Yeet {
    _0: Option<Expr>
  }
  Become {
    _0: Expr
  }
  IncludedBytes {
    _0: ByteSymbol
  }
  FormatArgs {
    _0: FormatArgs
  }
  UnsafeBinderCast {
    _0: UnsafeBinderCastKind
    _1: Expr
    _2: Option<Ty>
  }
  GcaMacro {
    _0: Expr
  }
  Err {
    _0: ErrorGuaranteed
  }
  Dummy
}

union ForLoopKind {
  For
  ForAwait
}

union CoroutineKind {
  Async
  Gen
  AsyncGen
}

union UnsafeBinderCastKind {
  Wrap
  Unwrap
}

type QSelf {
  ty: Ty
  path_span: Span
  position: Int
}

union CaptureBy {
  Value {
    move_kw: Span
  }
  Ref
  Use {
    use_kw: Span
  }
}

union ClosureBinder {
  NotPresent
  For {
    span: Span
    generic_params: List<GenericParam>
  }
}

type MacCall {
  path: Path
  args: DelimArgs
}

union AttrArgs {
  Empty
  Delimited {
    _0: DelimArgs
  }
  Eq {
    eq_span: Span
    expr: Expr
  }
}

type DelimArgs {
  dspan: DelimSpan
  delim: Delimiter
  tokens: TokenStream
}

type MacroDef {
  body: DelimArgs
  macro_rules: Bool
  eii_declaration: Option<EiiDecl>
}

type EiiDecl {
  foreign_item: Path
  impl_unsafe: Bool
}

union StrStyle {
  Cooked
  Raw {
    _0: Int
  }
}

union MatchKind {
  Prefix
  Postfix
}

union YieldKind {
  Prefix {
    _0: Option<Expr>
  }
  Postfix {
    _0: Expr
  }
}

type StrLit {
  symbol: Symbol
  suffix: Option<Symbol>
  symbol_unescaped: Symbol
  style: StrStyle
  span: Span
}

type MutTy {
  ty: Ty
  mutbl: Mutability
}

type FnSig {
  header: FnHeader
  decl: FnDecl
  span: Span
}

type AssocItemConstraint {
  ident: Ident
  gen_args: Option<GenericArgs>
  kind: AssocItemConstraintKind
  span: Span
}

union Term {
  Ty {
    _0: Ty
  }
  Const {
    _0: AnonConst
  }
}

union AssocItemConstraintKind {
  Equality {
    term: Term
  }
  Bound {
    bounds: GenericBounds
  }
}

type Ty {
  kind: TyKind
  span: Span
}

type FnPtrTy {
  safety: Safety
  ext: Extern
  generic_params: List<GenericParam>
  decl: FnDecl
  decl_span: Span
}

type UnsafeBinderTy {
  generic_params: List<GenericParam>
  inner_ty: Ty
}

union TyKind {
  Slice {
    _0: Ty
  }
  Array {
    _0: Ty
    _1: AnonConst
  }
  Ptr {
    _0: MutTy
  }
  Ref {
    _0: Option<Lifetime>
    _1: MutTy
  }
  PinnedRef {
    _0: Option<Lifetime>
    _1: MutTy
  }
  FnPtr {
    _0: FnPtrTy
  }
  UnsafeBinder {
    _0: UnsafeBinderTy
  }
  Never
  Tup {
    _0: List<Ty>
  }
  Path {
    _0: Option<QSelf>
    _1: Path
  }
  TraitObject {
    _0: GenericBounds
    _1: TraitObjectSyntax
  }
  ImplTrait {
    _0: NodeId
    _1: GenericBounds
  }
  Paren {
    _0: Ty
  }
  Infer
  ImplicitSelf
  MacCall {
    _0: MacCall
  }
  CVarArgs
  Pat {
    _0: Ty
    _1: TyPat
  }
  FieldOf {
    _0: Ty
    _1: Option<Ident>
    _2: Ident
  }
  View {
    _0: Ty
    _1: List<Ident>
  }
  GcaMacro {
    _0: Expr
  }
  Dummy
  Err {
    _0: ErrorGuaranteed
  }
}

type TyPat {
  kind: TyPatKind
  span: Span
}

union TyPatKind {
  Range {
    _0: Option<AnonConst>
    _1: Option<AnonConst>
    _2: Spanned<RangeEnd>
  }
  NotNull
  Or {
    _0: List<TyPat>
  }
  Err {
    _0: ErrorGuaranteed
  }
}

union TraitObjectSyntax {
  Dyn
  None
}

union PreciseCapturingArg {
  Lifetime {
    _0: Lifetime
  }
  Arg {
    _0: Path
    _1: NodeId
  }
}

union InlineAsmRegOrRegClass {
  Reg {
    _0: Symbol
  }
  RegClass {
    _0: Symbol
  }
}

type InlineAsmOptions {
  _0: Int
}

union InlineAsmTemplatePiece {
  String {
    _0: Cow
  }
  Placeholder {
    operand_idx: Int
    modifier: Option<char>
    span: Span
  }
}

type InlineAsmSym {
  qself: Option<QSelf>
  path: Path
}

union InlineAsmOperand {
  In {
    reg: InlineAsmRegOrRegClass
    expr: Expr
  }
  Out {
    reg: InlineAsmRegOrRegClass
    late: Bool
    expr: Option<Expr>
  }
  InOut {
    reg: InlineAsmRegOrRegClass
    late: Bool
    expr: Expr
  }
  SplitInOut {
    reg: InlineAsmRegOrRegClass
    late: Bool
    in_expr: Expr
    out_expr: Option<Expr>
  }
  Const {
    anon_const: AnonConst
  }
  Sym {
    sym: InlineAsmSym
  }
  Label {
    block: Block
  }
}

union AsmMacro {
  Asm
  GlobalAsm
  NakedAsm
}

type InlineAsm {
  asm_macro: AsmMacro
  template: List<InlineAsmTemplatePiece>
  template_strs: List<Tuple3<Symbol, Option<Symbol>, Span>>
  operands: List<Tuple2<InlineAsmOperand, Span>>
  clobber_abis: List<Tuple2<Symbol, Span>>
  options: InlineAsmOptions
  line_spans: List<Span>
}

type Param {
  attrs: AttrVec
  ty: Ty
  pat: Pat
  span: Span
  is_placeholder: Bool
}

type FnDecl {
  inputs: List<Param>
  output: FnRetTy
}

union IsAuto {
  Yes
  No
}

union Safety {
  Unsafe {
    _0: Span
  }
  Safe {
    _0: Span
  }
  Default
}

type CoroutineMarker {
  kind: CoroutineKind
  span: Span
}

union Const {
  Yes {
    _0: Span
  }
  No
}

union Defaultness {
  Implicit
  Default {
    _0: Span
  }
  Final {
    _0: Span
  }
}

union ImplPolarity {
  Positive
  Negative {
    _0: Span
  }
}

union BoundPolarity {
  Positive
  Negative {
    _0: Span
  }
  Maybe {
    _0: Span
  }
}

union BoundConstness {
  Never
  Always {
    _0: Span
  }
  Maybe {
    _0: Span
  }
}

union BoundAsyncness {
  Normal
  Async {
    _0: Span
  }
}

union FnRetTy {
  Default {
    _0: Span
  }
  Ty {
    _0: Ty
  }
}

union Inline {
  Yes
  No {
    had_parse_error: Result
  }
}

union ModKind {
  Loaded {
    _0: List<Item<ItemKind>>
    _1: Inline
    _2: ModSpans
  }
  Unloaded
}

type ModSpans {
  inner_span: Span
  inject_use_span: Span
}

type ForeignMod {
  extern_span: Span
  safety: Safety
  abi: Option<StrLit>
  items: List<ForeignItem>
}

type EnumDef {
  variants: List<Variant>
}

type Variant {
  attrs: AttrVec
  span: Span
  vis: Visibility
  ident: Ident
  data: VariantData
  disr_expr: Option<AnonConst>
  is_placeholder: Bool
}

union UseTreeKind {
  Simple {
    _0: Option<Ident>
  }
  Nested {
    items: List<UseTreeAndId>
    span: Span
  }
  Glob {
    _0: Span
  }
}

type UseTree {
  prefix: Path
  kind: UseTreeKind
}

type UseTreeAndId {
  inner: UseTree
}

union AttrStyle {
  Outer
  Inner
}

alias AttrVec = List<Attribute>

type Attribute {
  kind: AttrKind
  id: AttrId
  style: AttrStyle
  span: Span
}

union AttrKind {
  Normal {
    _0: NormalAttr
  }
  Synthetic {
    _0: SyntheticAttr
  }
  DocComment {
    _0: CommentKind
    _1: Symbol
  }
}

type NormalAttr {
  item: AttrItem
}

type AttrItem {
  unsafety: Safety
  path: Path
  args: AttrArgs
  span: Span
}

union SyntheticAttr {
  CfgTrace {
    _0: CfgEntry
  }
  CfgAttrTrace {
    _0: CfgEntry
  }
}

type TraitRef {
  path: Path
}

union Parens {
  Yes
  No
}

type PolyTraitRef {
  bound_generic_params: List<GenericParam>
  modifiers: TraitBoundModifiers
  trait_ref: TraitRef
  span: Span
  parens: Parens
}

type Visibility {
  kind: VisibilityKind
  span: Span
}

union VisibilityKind {
  Public
  Restricted {
    path: Path
    shorthand: Bool
  }
  Inherited
}

type ImplRestriction {
  kind: RestrictionKind
  span: Span
}

type MutRestriction {
  kind: RestrictionKind
  span: Span
}

union RestrictionKind {
  Unrestricted
  Restricted {
    path: Path
    shorthand: Bool
  }
}

type FieldDef {
  attrs: AttrVec
  span: Span
  vis: Visibility
  extras: Option<FieldDefExtras>
  ident: Option<Ident>
  ty: Ty
  is_placeholder: Bool
}

type FieldDefExtras {
  safety: Safety
  mut_restriction: MutRestriction
  default: Option<AnonConst>
}

union Recovered {
  No
  Yes {
    _0: ErrorGuaranteed
  }
}

union VariantData {
  Struct {
    fields: List<FieldDef>
    recovered: Recovered
  }
  Tuple {
    _0: List<FieldDef>
    _1: NodeId
  }
  Unit {
    _0: NodeId
  }
}

type Item<K> {
  attrs: AttrVec
  span: Span
  vis: Visibility
  kind: K
}

union Extern {
  None
  Implicit {
    _0: Span
  }
  Explicit {
    _0: StrLit
    _1: Span
  }
}

type FnHeader {
  constness: Const
  coroutine_marker: Option<CoroutineMarker>
  safety: Safety
  ext: Extern
}

type TraitAlias {
  constness: Const
  ident: Ident
  generics: Generics
  bounds: GenericBounds
}

type Trait {
  impl_restriction: ImplRestriction
  constness: Const
  safety: Safety
  is_auto: IsAuto
  ident: Ident
  generics: Generics
  bounds: GenericBounds
  items: List<AssocItem>
}

type TyAlias {
  defaultness: Defaultness
  ident: Ident
  generics: Generics
  after_where_clause: WhereClause
  bounds: GenericBounds
  ty: Option<Ty>
}

type Impl {
  generics: Generics
  constness: Const
  of_trait: Option<TraitImplHeader>
  self_ty: Ty
  items: List<AssocItem>
}

type TraitImplHeader {
  defaultness: Defaultness
  safety: Safety
  polarity: ImplPolarity
  trait_ref: TraitRef
}

type FnContract {
  declarations: List<Stmt>
  requires: Option<Expr>
  ensures: Option<Expr>
}

type Fn {
  defaultness: Defaultness
  ident: Ident
  generics: Generics
  sig: FnSig
  contract: Option<FnContract>
  define_opaque: Option<List<Tuple2<NodeId, Path>>>
  body: Option<Block>
  eii_impl: Option<EiiImpl>
}

type EiiImpl {
  eii_macro_path: Path
  known_eii_macro_resolution: Option<Path>
  impl_safety: Safety
  span: Span
  inner_span: Span
  is_default: Bool
}

union DelegationSource {
  Single
  List {
    _0: LocalExpnId
  }
  Glob
}

type Delegation {
  qself: Option<QSelf>
  path: Path
  ident: Ident
  rename: Option<Ident>
  body: Option<Block>
  source: DelegationSource
}

union DelegationSuffixes {
  List {
    _0: List<Tuple2<Ident, Option<Ident>>>
  }
  Glob {
    _0: Span
  }
}

type DelegationMac {
  qself: Option<QSelf>
  prefix: Path
  suffixes: DelegationSuffixes
  body: Option<Block>
}

type StaticItem {
  ident: Ident
  ty: Ty
  safety: Safety
  mutability: Mutability
  expr: Option<Expr>
  define_opaque: Option<List<Tuple2<NodeId, Path>>>
  eii_impl: Option<EiiImpl>
}

type ConstItem {
  defaultness: Defaultness
  ident: Ident
  generics: Generics
  ty: Ty
  body: Option<Expr>
  define_opaque: Option<List<Tuple2<NodeId, Path>>>
}

type ConstBlockItem {
  span: Span
  block: Block
}

type Guard {
  cond: Expr
  span_with_leading_if: Span
}

type TestBinderConstraints {
  generics: Generics
  body: TestBinderBody
}

type TestBinderBody {
  foralls: List<TestBinderForall>
  exists: List<TestBinderExists>
  constraints: List<TestBinderConstraint>
  predicates: List<WhereClause>
}

type TestBinderForall {
  span: Span
  generics: Generics
  body: TestBinderBody
  assert_on_exit: Option<List<TestBinderConstraint>>
}

type TestBinderExists {
  span: Span
  params: List<GenericParam>
  body: TestBinderBody
}

union TestBinderConstraint {
  And {
    items: List<TestBinderConstraint>
  }
  Or {
    items: List<TestBinderConstraint>
  }
  Lifetime {
    lhs: Lifetime
    rhs: Lifetime
  }
  PlaceholderOutlives {
    lhs: Ty
    rhs: Lifetime
  }
  AliasOutlives {
    bound_type_constraint: TestBinderBoundTypeConstraint
  }
}

type TestBinderBoundTypeConstraint {
  span: Span
  params: List<GenericParam>
  lhs: Ty
  rhs: Lifetime
}

union ItemKind {
  ExternCrate {
    _0: Option<Symbol>
    _1: Ident
  }
  Use {
    _0: UseTree
  }
  Static {
    _0: StaticItem
  }
  Const {
    _0: ConstItem
  }
  ConstBlock {
    _0: ConstBlockItem
  }
  Fn {
    _0: Fn
  }
  Mod {
    _0: Safety
    _1: Ident
    _2: ModKind
  }
  ForeignMod {
    _0: ForeignMod
  }
  GlobalAsm {
    _0: InlineAsm
  }
  TyAlias {
    _0: TyAlias
  }
  Enum {
    _0: Ident
    _1: Generics
    _2: EnumDef
  }
  Struct {
    _0: Ident
    _1: Generics
    _2: VariantData
  }
  Union {
    _0: Ident
    _1: Generics
    _2: VariantData
  }
  Trait {
    _0: Trait
  }
  TraitAlias {
    _0: TraitAlias
  }
  Impl {
    _0: Impl
  }
  MacCall {
    _0: MacCall
  }
  MacroDef {
    _0: Ident
    _1: MacroDef
  }
  Delegation {
    _0: Delegation
  }
  DelegationMac {
    _0: DelegationMac
  }
  TestBinderConstraints {
    _0: TestBinderConstraints
  }
}

alias AssocItem = Item<AssocItemKind>

union AssocItemKind {
  Const {
    _0: ConstItem
  }
  Fn {
    _0: Fn
  }
  Type {
    _0: TyAlias
  }
  MacCall {
    _0: MacCall
  }
  Delegation {
    _0: Delegation
  }
  DelegationMac {
    _0: DelegationMac
  }
}

union ForeignItemKind {
  Static {
    _0: StaticItem
  }
  Fn {
    _0: Fn
  }
  TyAlias {
    _0: TyAlias
  }
  MacCall {
    _0: MacCall
  }
}

alias ForeignItem = Item<ForeignItemKind>

type ErrorGuaranteed {
  _0: Opaque
}

type Spanned<T> {
  node: T
  span: Span
}
