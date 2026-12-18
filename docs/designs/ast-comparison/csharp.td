# Roslyn 5.12.0-1.26529.118+297acf930fb0f5c07fd4e51d78e521b4ad2e5d1f C# syntax tree, from the Syntax.xml it is generated from.
# Source: https://github.com/dotnet/dotnet/blob/297acf930fb0f5c07fd4e51d78e521b4ad2e5d1f/src/roslyn/src/Compilers/CSharp/Portable/Syntax/Syntax.xml
# (MIT, Copyright (c) .NET Foundation and Contributors). Tokens the grammar fixes are left out.
# Generated; do not edit.
typeDiagram

# An identifier, literal or keyword token; its text.
alias SyntaxToken = String

union CSharpSyntaxNode {
  SyntaxToken { _0: SyntaxToken }
  StructuredTriviaSyntax { _0: StructuredTriviaSyntax }
  TypeArgumentListSyntax { _0: TypeArgumentListSyntax }
  ArrayRankSpecifierSyntax { _0: ArrayRankSpecifierSyntax }
  FunctionPointerParameterListSyntax { _0: FunctionPointerParameterListSyntax }
  FunctionPointerCallingConventionSyntax { _0: FunctionPointerCallingConventionSyntax }
  FunctionPointerUnmanagedCallingConventionListSyntax { _0: FunctionPointerUnmanagedCallingConventionListSyntax }
  FunctionPointerUnmanagedCallingConventionSyntax { _0: FunctionPointerUnmanagedCallingConventionSyntax }
  TupleElementSyntax { _0: TupleElementSyntax }
  ExpressionOrPatternSyntax { _0: ExpressionOrPatternSyntax }
  BaseArgumentListSyntax { _0: BaseArgumentListSyntax }
  ArgumentSyntax { _0: ArgumentSyntax }
  BaseExpressionColonSyntax { _0: BaseExpressionColonSyntax }
  AnonymousObjectMemberDeclaratorSyntax { _0: AnonymousObjectMemberDeclaratorSyntax }
  CollectionElementSyntax { _0: CollectionElementSyntax }
  QueryClauseSyntax { _0: QueryClauseSyntax }
  SelectOrGroupClauseSyntax { _0: SelectOrGroupClauseSyntax }
  QueryBodySyntax { _0: QueryBodySyntax }
  JoinIntoClauseSyntax { _0: JoinIntoClauseSyntax }
  OrderingSyntax { _0: OrderingSyntax }
  QueryContinuationSyntax { _0: QueryContinuationSyntax }
  WhenClauseSyntax { _0: WhenClauseSyntax }
  PositionalPatternClauseSyntax { _0: PositionalPatternClauseSyntax }
  PropertyPatternClauseSyntax { _0: PropertyPatternClauseSyntax }
  SubpatternSyntax { _0: SubpatternSyntax }
  InterpolatedStringContentSyntax { _0: InterpolatedStringContentSyntax }
  InterpolationAlignmentClauseSyntax { _0: InterpolationAlignmentClauseSyntax }
  InterpolationFormatClauseSyntax { _0: InterpolationFormatClauseSyntax }
  StatementSyntax { _0: StatementSyntax }
  VariableDeclarationSyntax { _0: VariableDeclarationSyntax }
  VariableDeclaratorSyntax { _0: VariableDeclaratorSyntax }
  EqualsValueClauseSyntax { _0: EqualsValueClauseSyntax }
  VariableDesignationSyntax { _0: VariableDesignationSyntax }
  ElseClauseSyntax { _0: ElseClauseSyntax }
  SwitchSectionSyntax { _0: SwitchSectionSyntax }
  SwitchLabelSyntax { _0: SwitchLabelSyntax }
  SwitchExpressionArmSyntax { _0: SwitchExpressionArmSyntax }
  CatchClauseSyntax { _0: CatchClauseSyntax }
  CatchDeclarationSyntax { _0: CatchDeclarationSyntax }
  CatchFilterClauseSyntax { _0: CatchFilterClauseSyntax }
  FinallyClauseSyntax { _0: FinallyClauseSyntax }
  CompilationUnitSyntax { _0: CompilationUnitSyntax }
  ExternAliasDirectiveSyntax { _0: ExternAliasDirectiveSyntax }
  UsingDirectiveSyntax { _0: UsingDirectiveSyntax }
  MemberDeclarationSyntax { _0: MemberDeclarationSyntax }
  AttributeListSyntax { _0: AttributeListSyntax }
  AttributeTargetSpecifierSyntax { _0: AttributeTargetSpecifierSyntax }
  AttributeSyntax { _0: AttributeSyntax }
  AttributeArgumentListSyntax { _0: AttributeArgumentListSyntax }
  AttributeArgumentSyntax { _0: AttributeArgumentSyntax }
  NameEqualsSyntax { _0: NameEqualsSyntax }
  TypeParameterListSyntax { _0: TypeParameterListSyntax }
  TypeParameterSyntax { _0: TypeParameterSyntax }
  BaseListSyntax { _0: BaseListSyntax }
  BaseTypeSyntax { _0: BaseTypeSyntax }
  TypeParameterConstraintClauseSyntax { _0: TypeParameterConstraintClauseSyntax }
  TypeParameterConstraintSyntax { _0: TypeParameterConstraintSyntax }
  AllowsConstraintSyntax { _0: AllowsConstraintSyntax }
  ExplicitInterfaceSpecifierSyntax { _0: ExplicitInterfaceSpecifierSyntax }
  ConstructorInitializerSyntax { _0: ConstructorInitializerSyntax }
  ArrowExpressionClauseSyntax { _0: ArrowExpressionClauseSyntax }
  AccessorListSyntax { _0: AccessorListSyntax }
  AccessorDeclarationSyntax { _0: AccessorDeclarationSyntax }
  BaseParameterListSyntax { _0: BaseParameterListSyntax }
  BaseParameterSyntax { _0: BaseParameterSyntax }
  CrefSyntax { _0: CrefSyntax }
  BaseCrefParameterListSyntax { _0: BaseCrefParameterListSyntax }
  CrefParameterSyntax { _0: CrefParameterSyntax }
  XmlNodeSyntax { _0: XmlNodeSyntax }
  XmlElementStartTagSyntax { _0: XmlElementStartTagSyntax }
  XmlElementEndTagSyntax { _0: XmlElementEndTagSyntax }
  XmlNameSyntax { _0: XmlNameSyntax }
  XmlPrefixSyntax { _0: XmlPrefixSyntax }
  XmlAttributeSyntax { _0: XmlAttributeSyntax }
  LineDirectivePositionSyntax { _0: LineDirectivePositionSyntax }
}

union StructuredTriviaSyntax {
  SkippedTokensTriviaSyntax { _0: SkippedTokensTriviaSyntax }
  DocumentationCommentTriviaSyntax { _0: DocumentationCommentTriviaSyntax }
  DirectiveTriviaSyntax { _0: DirectiveTriviaSyntax }
}

union NameSyntax {
  SimpleNameSyntax { _0: SimpleNameSyntax }
  QualifiedNameSyntax { _0: QualifiedNameSyntax }
  AliasQualifiedNameSyntax { _0: AliasQualifiedNameSyntax }
}

union SimpleNameSyntax {
  IdentifierNameSyntax { _0: IdentifierNameSyntax }
  GenericNameSyntax { _0: GenericNameSyntax }
}

type IdentifierNameSyntax {
  identifier: IdentifierNameSyntaxIdentifier
}

type QualifiedNameSyntax {
  left: NameSyntax
  right: SimpleNameSyntax
}

type GenericNameSyntax {
  typeArgumentList: TypeArgumentListSyntax
}

type TypeArgumentListSyntax {
  arguments: List<TypeSyntax>
}

type AliasQualifiedNameSyntax {
  alias_: IdentifierNameSyntax
  name: SimpleNameSyntax
}

union TypeSyntax {
  NameSyntax { _0: NameSyntax }
  PredefinedTypeSyntax { _0: PredefinedTypeSyntax }
  ArrayTypeSyntax { _0: ArrayTypeSyntax }
  PointerTypeSyntax { _0: PointerTypeSyntax }
  FunctionPointerTypeSyntax { _0: FunctionPointerTypeSyntax }
  NullableTypeSyntax { _0: NullableTypeSyntax }
  TupleTypeSyntax { _0: TupleTypeSyntax }
  OmittedTypeArgumentSyntax { _0: OmittedTypeArgumentSyntax }
  RefTypeSyntax { _0: RefTypeSyntax }
  ScopedTypeSyntax { _0: ScopedTypeSyntax }
}

type PredefinedTypeSyntax {
  keyword: PredefinedTypeSyntaxKeyword
}

type ArrayTypeSyntax {
  elementType: TypeSyntax
  rankSpecifiers: List<ArrayRankSpecifierSyntax>
}

type ArrayRankSpecifierSyntax {
  sizes: List<ExpressionSyntax>
}

type PointerTypeSyntax {
  elementType: TypeSyntax
}

type FunctionPointerTypeSyntax {
  callingConvention: Option<FunctionPointerCallingConventionSyntax>
  parameterList: FunctionPointerParameterListSyntax
}

type FunctionPointerParameterListSyntax {
  parameters: List<FunctionPointerParameterSyntax>
}

type FunctionPointerCallingConventionSyntax {
  managedOrUnmanagedKeyword: FunctionPointerCallingConventionSyntaxManagedOrUnmanagedKeyword
  unmanagedCallingConventionList: Option<FunctionPointerUnmanagedCallingConventionListSyntax>
}

type FunctionPointerUnmanagedCallingConventionListSyntax {
  callingConventions: List<FunctionPointerUnmanagedCallingConventionSyntax>
}

type FunctionPointerUnmanagedCallingConventionSyntax {

}

type NullableTypeSyntax {
  elementType: TypeSyntax
}

type TupleTypeSyntax {
  elements: List<TupleElementSyntax>
}

type TupleElementSyntax {
  type_: TypeSyntax
  identifier: Option<SyntaxToken>
}

type OmittedTypeArgumentSyntax {

}

type RefTypeSyntax {
  readOnlyKeyword: Option<SyntaxToken>
  type_: TypeSyntax
}

type ScopedTypeSyntax {
  type_: TypeSyntax
}

union ExpressionOrPatternSyntax {
  ExpressionSyntax { _0: ExpressionSyntax }
  PatternSyntax { _0: PatternSyntax }
}

union ExpressionSyntax {
  TypeSyntax { _0: TypeSyntax }
  ParenthesizedExpressionSyntax { _0: ParenthesizedExpressionSyntax }
  TupleExpressionSyntax { _0: TupleExpressionSyntax }
  PrefixUnaryExpressionSyntax { _0: PrefixUnaryExpressionSyntax }
  AwaitExpressionSyntax { _0: AwaitExpressionSyntax }
  PostfixUnaryExpressionSyntax { _0: PostfixUnaryExpressionSyntax }
  MemberAccessExpressionSyntax { _0: MemberAccessExpressionSyntax }
  ConditionalAccessExpressionSyntax { _0: ConditionalAccessExpressionSyntax }
  MemberBindingExpressionSyntax { _0: MemberBindingExpressionSyntax }
  ElementBindingExpressionSyntax { _0: ElementBindingExpressionSyntax }
  RangeExpressionSyntax { _0: RangeExpressionSyntax }
  ImplicitElementAccessSyntax { _0: ImplicitElementAccessSyntax }
  BinaryExpressionSyntax { _0: BinaryExpressionSyntax }
  AssignmentExpressionSyntax { _0: AssignmentExpressionSyntax }
  ConditionalExpressionSyntax { _0: ConditionalExpressionSyntax }
  InstanceExpressionSyntax { _0: InstanceExpressionSyntax }
  LiteralExpressionSyntax { _0: LiteralExpressionSyntax }
  FieldExpressionSyntax { _0: FieldExpressionSyntax }
  MakeRefExpressionSyntax { _0: MakeRefExpressionSyntax }
  RefTypeExpressionSyntax { _0: RefTypeExpressionSyntax }
  RefValueExpressionSyntax { _0: RefValueExpressionSyntax }
  CheckedExpressionSyntax { _0: CheckedExpressionSyntax }
  UnsafeExpressionSyntax { _0: UnsafeExpressionSyntax }
  DefaultExpressionSyntax { _0: DefaultExpressionSyntax }
  TypeOfExpressionSyntax { _0: TypeOfExpressionSyntax }
  SizeOfExpressionSyntax { _0: SizeOfExpressionSyntax }
  InvocationExpressionSyntax { _0: InvocationExpressionSyntax }
  ElementAccessExpressionSyntax { _0: ElementAccessExpressionSyntax }
  DeclarationExpressionSyntax { _0: DeclarationExpressionSyntax }
  CastExpressionSyntax { _0: CastExpressionSyntax }
  AnonymousFunctionExpressionSyntax { _0: AnonymousFunctionExpressionSyntax }
  RefExpressionSyntax { _0: RefExpressionSyntax }
  InitializerExpressionSyntax { _0: InitializerExpressionSyntax }
  BaseObjectCreationExpressionSyntax { _0: BaseObjectCreationExpressionSyntax }
  WithExpressionSyntax { _0: WithExpressionSyntax }
  AnonymousObjectCreationExpressionSyntax { _0: AnonymousObjectCreationExpressionSyntax }
  ArrayCreationExpressionSyntax { _0: ArrayCreationExpressionSyntax }
  ImplicitArrayCreationExpressionSyntax { _0: ImplicitArrayCreationExpressionSyntax }
  StackAllocArrayCreationExpressionSyntax { _0: StackAllocArrayCreationExpressionSyntax }
  ImplicitStackAllocArrayCreationExpressionSyntax { _0: ImplicitStackAllocArrayCreationExpressionSyntax }
  CollectionExpressionSyntax { _0: CollectionExpressionSyntax }
  QueryExpressionSyntax { _0: QueryExpressionSyntax }
  OmittedArraySizeExpressionSyntax { _0: OmittedArraySizeExpressionSyntax }
  InterpolatedStringExpressionSyntax { _0: InterpolatedStringExpressionSyntax }
  IsPatternExpressionSyntax { _0: IsPatternExpressionSyntax }
  ThrowExpressionSyntax { _0: ThrowExpressionSyntax }
  SwitchExpressionSyntax { _0: SwitchExpressionSyntax }
}

type ParenthesizedExpressionSyntax {
  expression: ExpressionSyntax
}

type TupleExpressionSyntax {
  arguments: List<ArgumentSyntax>
}

type PrefixUnaryExpressionSyntax {
  kind: PrefixUnaryExpressionSyntaxKind
  operand: ExpressionSyntax
}

type AwaitExpressionSyntax {
  expression: ExpressionSyntax
}

type PostfixUnaryExpressionSyntax {
  kind: PostfixUnaryExpressionSyntaxKind
  operand: ExpressionSyntax
}

type MemberAccessExpressionSyntax {
  kind: MemberAccessExpressionSyntaxKind
  expression: ExpressionSyntax
  name: SimpleNameSyntax
}

type ConditionalAccessExpressionSyntax {
  expression: ExpressionSyntax
  whenNotNull: ExpressionSyntax
}

type MemberBindingExpressionSyntax {
  name: SimpleNameSyntax
}

type ElementBindingExpressionSyntax {
  argumentList: BracketedArgumentListSyntax
}

type RangeExpressionSyntax {
  leftOperand: Option<ExpressionSyntax>
  rightOperand: Option<ExpressionSyntax>
}

type ImplicitElementAccessSyntax {
  argumentList: BracketedArgumentListSyntax
}

type BinaryExpressionSyntax {
  kind: BinaryExpressionSyntaxKind
  left: ExpressionSyntax
  right: ExpressionSyntax
}

type AssignmentExpressionSyntax {
  kind: AssignmentExpressionSyntaxKind
  left: ExpressionSyntax
  right: ExpressionSyntax
}

type ConditionalExpressionSyntax {
  condition: ExpressionSyntax
  whenTrue: ExpressionSyntax
  whenFalse: ExpressionSyntax
}

union InstanceExpressionSyntax {
  ThisExpressionSyntax { _0: ThisExpressionSyntax }
  BaseExpressionSyntax { _0: BaseExpressionSyntax }
}

type ThisExpressionSyntax {

}

type BaseExpressionSyntax {

}

type LiteralExpressionSyntax {
  kind: LiteralExpressionSyntaxKind
  token: LiteralExpressionSyntaxToken
}

type FieldExpressionSyntax {

}

type MakeRefExpressionSyntax {
  expression: ExpressionSyntax
}

type RefTypeExpressionSyntax {
  expression: ExpressionSyntax
}

type RefValueExpressionSyntax {
  expression: ExpressionSyntax
  type_: TypeSyntax
}

type CheckedExpressionSyntax {
  kind: CheckedExpressionSyntaxKind
  expression: ExpressionSyntax
}

type UnsafeExpressionSyntax {
  expression: ExpressionSyntax
}

type DefaultExpressionSyntax {
  type_: TypeSyntax
}

type TypeOfExpressionSyntax {
  type_: TypeSyntax
}

type SizeOfExpressionSyntax {
  type_: TypeSyntax
}

type InvocationExpressionSyntax {
  expression: ExpressionSyntax
  argumentList: ArgumentListSyntax
}

type ElementAccessExpressionSyntax {
  expression: ExpressionSyntax
  argumentList: BracketedArgumentListSyntax
}

union BaseArgumentListSyntax {
  ArgumentListSyntax { _0: ArgumentListSyntax }
  BracketedArgumentListSyntax { _0: BracketedArgumentListSyntax }
}

type ArgumentListSyntax {
  arguments: List<ArgumentSyntax>
}

type BracketedArgumentListSyntax {
  arguments: List<ArgumentSyntax>
}

type ArgumentSyntax {
  nameColon: Option<NameColonSyntax>
  refKindKeyword: Option<ArgumentSyntaxRefKindKeyword>
  expression: ExpressionSyntax
}

union BaseExpressionColonSyntax {
  ExpressionColonSyntax { _0: ExpressionColonSyntax }
  NameColonSyntax { _0: NameColonSyntax }
}

type ExpressionColonSyntax {
  expression: ExpressionSyntax
  colonToken: SyntaxToken
}

type NameColonSyntax {
  expression: ExpressionSyntax
  name: IdentifierNameSyntax
  colonToken: SyntaxToken
}

type DeclarationExpressionSyntax {
  type_: TypeSyntax
  designation: VariableDesignationSyntax
}

type CastExpressionSyntax {
  type_: TypeSyntax
  expression: ExpressionSyntax
}

union AnonymousFunctionExpressionSyntax {
  AnonymousMethodExpressionSyntax { _0: AnonymousMethodExpressionSyntax }
  LambdaExpressionSyntax { _0: LambdaExpressionSyntax }
}

type AnonymousMethodExpressionSyntax {
  modifiers: List<SyntaxToken>
  parameterList: Option<ParameterListSyntax>
  block: BlockSyntax
  expressionBody: Option<ExpressionSyntax>
}

union LambdaExpressionSyntax {
  SimpleLambdaExpressionSyntax { _0: SimpleLambdaExpressionSyntax }
  ParenthesizedLambdaExpressionSyntax { _0: ParenthesizedLambdaExpressionSyntax }
}

type SimpleLambdaExpressionSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  parameter: ParameterSyntax
  block: Option<BlockSyntax>
  expressionBody: Option<ExpressionSyntax>
}

type RefExpressionSyntax {
  expression: ExpressionSyntax
}

type ParenthesizedLambdaExpressionSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  returnType: Option<TypeSyntax>
  parameterList: ParameterListSyntax
  block: Option<BlockSyntax>
  expressionBody: Option<ExpressionSyntax>
}

type InitializerExpressionSyntax {
  kind: InitializerExpressionSyntaxKind
  expressions: List<ExpressionSyntax>
}

union BaseObjectCreationExpressionSyntax {
  ImplicitObjectCreationExpressionSyntax { _0: ImplicitObjectCreationExpressionSyntax }
  ObjectCreationExpressionSyntax { _0: ObjectCreationExpressionSyntax }
}

type ImplicitObjectCreationExpressionSyntax {
  argumentList: ArgumentListSyntax
  initializer: Option<InitializerExpressionSyntax>
}

type ObjectCreationExpressionSyntax {
  type_: TypeSyntax
  argumentList: Option<ArgumentListSyntax>
  initializer: Option<InitializerExpressionSyntax>
}

type WithExpressionSyntax {
  expression: ExpressionSyntax
  initializer: InitializerExpressionSyntax
}

type AnonymousObjectMemberDeclaratorSyntax {
  nameEquals: Option<NameEqualsSyntax>
  expression: ExpressionSyntax
}

type AnonymousObjectCreationExpressionSyntax {
  initializers: List<AnonymousObjectMemberDeclaratorSyntax>
}

type ArrayCreationExpressionSyntax {
  type_: ArrayTypeSyntax
  initializer: Option<InitializerExpressionSyntax>
}

type ImplicitArrayCreationExpressionSyntax {
  commas: List<SyntaxToken>
  initializer: InitializerExpressionSyntax
}

type StackAllocArrayCreationExpressionSyntax {
  type_: TypeSyntax
  initializer: Option<InitializerExpressionSyntax>
}

type ImplicitStackAllocArrayCreationExpressionSyntax {
  initializer: InitializerExpressionSyntax
}

type CollectionExpressionSyntax {
  elements: List<CollectionElementSyntax>
}

union CollectionElementSyntax {
  ExpressionElementSyntax { _0: ExpressionElementSyntax }
  SpreadElementSyntax { _0: SpreadElementSyntax }
  WithElementSyntax { _0: WithElementSyntax }
}

type ExpressionElementSyntax {
  expression: ExpressionSyntax
}

type SpreadElementSyntax {
  expression: ExpressionSyntax
}

type WithElementSyntax {
  argumentList: ArgumentListSyntax
}

union QueryClauseSyntax {
  FromClauseSyntax { _0: FromClauseSyntax }
  LetClauseSyntax { _0: LetClauseSyntax }
  JoinClauseSyntax { _0: JoinClauseSyntax }
  WhereClauseSyntax { _0: WhereClauseSyntax }
  OrderByClauseSyntax { _0: OrderByClauseSyntax }
}

union SelectOrGroupClauseSyntax {
  SelectClauseSyntax { _0: SelectClauseSyntax }
  GroupClauseSyntax { _0: GroupClauseSyntax }
}

type QueryExpressionSyntax {
  fromClause: FromClauseSyntax
  body: QueryBodySyntax
}

type QueryBodySyntax {
  clauses: List<QueryClauseSyntax>
  selectOrGroup: SelectOrGroupClauseSyntax
  continuation: Option<QueryContinuationSyntax>
}

type FromClauseSyntax {
  type_: Option<TypeSyntax>
  expression: ExpressionSyntax
}

type LetClauseSyntax {
  expression: ExpressionSyntax
}

type JoinClauseSyntax {
  type_: Option<TypeSyntax>
  inExpression: ExpressionSyntax
  leftExpression: ExpressionSyntax
  rightExpression: ExpressionSyntax
  into: Option<JoinIntoClauseSyntax>
}

type JoinIntoClauseSyntax {

}

type WhereClauseSyntax {
  condition: ExpressionSyntax
}

type OrderByClauseSyntax {
  orderings: List<OrderingSyntax>
}

type OrderingSyntax {
  kind: OrderingSyntaxKind
  expression: ExpressionSyntax
  ascendingOrDescendingKeyword: Option<OrderingSyntaxAscendingOrDescendingKeyword>
}

type SelectClauseSyntax {
  expression: ExpressionSyntax
}

type GroupClauseSyntax {
  groupExpression: ExpressionSyntax
  byExpression: ExpressionSyntax
}

type QueryContinuationSyntax {
  body: QueryBodySyntax
}

type OmittedArraySizeExpressionSyntax {

}

type InterpolatedStringExpressionSyntax {
  stringStartToken: InterpolatedStringExpressionSyntaxStringStartToken
  contents: List<InterpolatedStringContentSyntax>
  stringEndToken: InterpolatedStringExpressionSyntaxStringEndToken
}

type IsPatternExpressionSyntax {
  expression: ExpressionSyntax
  pattern: PatternSyntax
}

type ThrowExpressionSyntax {
  expression: ExpressionSyntax
}

type WhenClauseSyntax {
  condition: ExpressionSyntax
}

union PatternSyntax {
  DiscardPatternSyntax { _0: DiscardPatternSyntax }
  DeclarationPatternSyntax { _0: DeclarationPatternSyntax }
  VarPatternSyntax { _0: VarPatternSyntax }
  RecursivePatternSyntax { _0: RecursivePatternSyntax }
  ConstantPatternSyntax { _0: ConstantPatternSyntax }
  ParenthesizedPatternSyntax { _0: ParenthesizedPatternSyntax }
  RelationalPatternSyntax { _0: RelationalPatternSyntax }
  TypePatternSyntax { _0: TypePatternSyntax }
  BinaryPatternSyntax { _0: BinaryPatternSyntax }
  UnaryPatternSyntax { _0: UnaryPatternSyntax }
  ListPatternSyntax { _0: ListPatternSyntax }
  SlicePatternSyntax { _0: SlicePatternSyntax }
}

type DiscardPatternSyntax {

}

type DeclarationPatternSyntax {
  type_: TypeSyntax
  designation: VariableDesignationSyntax
}

type VarPatternSyntax {
  designation: VariableDesignationSyntax
}

type RecursivePatternSyntax {
  type_: Option<TypeSyntax>
  positionalPatternClause: Option<PositionalPatternClauseSyntax>
  propertyPatternClause: Option<PropertyPatternClauseSyntax>
  designation: Option<VariableDesignationSyntax>
}

type PositionalPatternClauseSyntax {
  subpatterns: List<SubpatternSyntax>
}

type PropertyPatternClauseSyntax {
  subpatterns: List<SubpatternSyntax>
}

type SubpatternSyntax {
  expressionColon: Option<BaseExpressionColonSyntax>
  pattern: PatternSyntax
}

type ConstantPatternSyntax {
  expression: ExpressionSyntax
}

type ParenthesizedPatternSyntax {
  pattern: PatternSyntax
}

type RelationalPatternSyntax {
  operatorToken: RelationalPatternSyntaxOperatorToken
  expression: ExpressionSyntax
}

type TypePatternSyntax {
  type_: TypeSyntax
}

type BinaryPatternSyntax {
  kind: BinaryPatternSyntaxKind
  left: PatternSyntax
  right: PatternSyntax
}

type UnaryPatternSyntax {
  pattern: PatternSyntax
}

type ListPatternSyntax {
  patterns: List<PatternSyntax>
  designation: Option<VariableDesignationSyntax>
}

type SlicePatternSyntax {
  pattern: Option<PatternSyntax>
}

union InterpolatedStringContentSyntax {
  InterpolatedStringTextSyntax { _0: InterpolatedStringTextSyntax }
  InterpolationSyntax { _0: InterpolationSyntax }
}

type InterpolatedStringTextSyntax {

}

type InterpolationSyntax {
  expression: ExpressionSyntax
  alignmentClause: Option<InterpolationAlignmentClauseSyntax>
  formatClause: Option<InterpolationFormatClauseSyntax>
}

type InterpolationAlignmentClauseSyntax {
  commaToken: SyntaxToken
  value: ExpressionSyntax
}

type InterpolationFormatClauseSyntax {
  colonToken: SyntaxToken
}

type GlobalStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  statement: StatementSyntax
}

union StatementSyntax {
  BlockSyntax { _0: BlockSyntax }
  LocalFunctionStatementSyntax { _0: LocalFunctionStatementSyntax }
  LocalDeclarationStatementSyntax { _0: LocalDeclarationStatementSyntax }
  ExpressionStatementSyntax { _0: ExpressionStatementSyntax }
  EmptyStatementSyntax { _0: EmptyStatementSyntax }
  LabeledStatementSyntax { _0: LabeledStatementSyntax }
  GotoStatementSyntax { _0: GotoStatementSyntax }
  BreakStatementSyntax { _0: BreakStatementSyntax }
  ContinueStatementSyntax { _0: ContinueStatementSyntax }
  ReturnStatementSyntax { _0: ReturnStatementSyntax }
  ThrowStatementSyntax { _0: ThrowStatementSyntax }
  YieldStatementSyntax { _0: YieldStatementSyntax }
  WhileStatementSyntax { _0: WhileStatementSyntax }
  DoStatementSyntax { _0: DoStatementSyntax }
  ForStatementSyntax { _0: ForStatementSyntax }
  CommonForEachStatementSyntax { _0: CommonForEachStatementSyntax }
  UsingStatementSyntax { _0: UsingStatementSyntax }
  FixedStatementSyntax { _0: FixedStatementSyntax }
  CheckedStatementSyntax { _0: CheckedStatementSyntax }
  UnsafeStatementSyntax { _0: UnsafeStatementSyntax }
  LockStatementSyntax { _0: LockStatementSyntax }
  IfStatementSyntax { _0: IfStatementSyntax }
  SwitchStatementSyntax { _0: SwitchStatementSyntax }
  TryStatementSyntax { _0: TryStatementSyntax }
}

type BlockSyntax {
  attributeLists: List<AttributeListSyntax>
  statements: List<StatementSyntax>
}

type LocalFunctionStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  returnType: TypeSyntax
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: ParameterListSyntax
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type LocalDeclarationStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  awaitKeyword: Option<SyntaxToken>
  usingKeyword: Option<SyntaxToken>
  modifiers: List<SyntaxToken>
  declaration: VariableDeclarationSyntax
}

type VariableDeclarationSyntax {
  type_: TypeSyntax
  variables: List<VariableDeclaratorSyntax>
}

type VariableDeclaratorSyntax {
  argumentList: Option<BracketedArgumentListSyntax>
  initializer: Option<EqualsValueClauseSyntax>
}

type EqualsValueClauseSyntax {
  value: ExpressionSyntax
}

union VariableDesignationSyntax {
  SingleVariableDesignationSyntax { _0: SingleVariableDesignationSyntax }
  DiscardDesignationSyntax { _0: DiscardDesignationSyntax }
  ParenthesizedVariableDesignationSyntax { _0: ParenthesizedVariableDesignationSyntax }
}

type SingleVariableDesignationSyntax {

}

type DiscardDesignationSyntax {

}

type ParenthesizedVariableDesignationSyntax {
  variables: List<VariableDesignationSyntax>
}

type ExpressionStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  expression: ExpressionSyntax
}

type EmptyStatementSyntax {
  attributeLists: List<AttributeListSyntax>
}

type LabeledStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  statement: StatementSyntax
}

type GotoStatementSyntax {
  kind: GotoStatementSyntaxKind
  attributeLists: List<AttributeListSyntax>
  caseOrDefaultKeyword: Option<GotoStatementSyntaxCaseOrDefaultKeyword>
  expression: Option<ExpressionSyntax>
}

type BreakStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  name: Option<IdentifierNameSyntax>
}

type ContinueStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  name: Option<IdentifierNameSyntax>
}

type ReturnStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  expression: Option<ExpressionSyntax>
}

type ThrowStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  expression: Option<ExpressionSyntax>
}

type YieldStatementSyntax {
  kind: YieldStatementSyntaxKind
  attributeLists: List<AttributeListSyntax>
  expression: Option<ExpressionSyntax>
}

type WhileStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  condition: ExpressionSyntax
  statement: StatementSyntax
}

type DoStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  statement: StatementSyntax
  condition: ExpressionSyntax
}

type ForStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  declaration: Option<VariableDeclarationSyntax>
  initializers: Option<List<ExpressionSyntax>>
  condition: Option<ExpressionSyntax>
  incrementors: List<ExpressionSyntax>
  statement: StatementSyntax
}

union CommonForEachStatementSyntax {
  ForEachStatementSyntax { _0: ForEachStatementSyntax }
  ForEachVariableStatementSyntax { _0: ForEachVariableStatementSyntax }
}

type ForEachStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  awaitKeyword: Option<SyntaxToken>
  type_: TypeSyntax
  expression: ExpressionSyntax
  statement: StatementSyntax
}

type ForEachVariableStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  awaitKeyword: Option<SyntaxToken>
  variable: ExpressionSyntax
  expression: ExpressionSyntax
  statement: StatementSyntax
}

type UsingStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  awaitKeyword: Option<SyntaxToken>
  declaration: Option<VariableDeclarationSyntax>
  expression: Option<ExpressionSyntax>
  statement: StatementSyntax
}

type FixedStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  declaration: VariableDeclarationSyntax
  statement: StatementSyntax
}

type CheckedStatementSyntax {
  kind: CheckedStatementSyntaxKind
  attributeLists: List<AttributeListSyntax>
  block: BlockSyntax
}

type UnsafeStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  block: BlockSyntax
}

type LockStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  expression: ExpressionSyntax
  statement: StatementSyntax
}

type IfStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  condition: ExpressionSyntax
  statement: StatementSyntax
  else: Option<ElseClauseSyntax>
}

type ElseClauseSyntax {
  statement: StatementSyntax
}

type SwitchStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  openParenToken: Option<SyntaxToken>
  expression: ExpressionSyntax
  closeParenToken: Option<SyntaxToken>
  sections: List<SwitchSectionSyntax>
}

type SwitchSectionSyntax {
  labels: List<SwitchLabelSyntax>
  statements: List<StatementSyntax>
}

union SwitchLabelSyntax {
  CasePatternSwitchLabelSyntax { _0: CasePatternSwitchLabelSyntax }
  CaseSwitchLabelSyntax { _0: CaseSwitchLabelSyntax }
  DefaultSwitchLabelSyntax { _0: DefaultSwitchLabelSyntax }
}

type CasePatternSwitchLabelSyntax {
  pattern: PatternSyntax
  whenClause: Option<WhenClauseSyntax>
  colonToken: SyntaxToken
}

type CaseSwitchLabelSyntax {
  value: ExpressionSyntax
  colonToken: SyntaxToken
}

type DefaultSwitchLabelSyntax {
  colonToken: SyntaxToken
}

type SwitchExpressionSyntax {
  governingExpression: ExpressionSyntax
  arms: List<SwitchExpressionArmSyntax>
}

type SwitchExpressionArmSyntax {
  pattern: PatternSyntax
  whenClause: Option<WhenClauseSyntax>
  expression: ExpressionSyntax
}

type TryStatementSyntax {
  attributeLists: List<AttributeListSyntax>
  block: BlockSyntax
  catches: List<CatchClauseSyntax>
  finally: Option<FinallyClauseSyntax>
}

type CatchClauseSyntax {
  declaration: Option<CatchDeclarationSyntax>
  filter: Option<CatchFilterClauseSyntax>
  block: BlockSyntax
}

type CatchDeclarationSyntax {
  type_: TypeSyntax
  identifier: Option<SyntaxToken>
}

type CatchFilterClauseSyntax {
  filterExpression: ExpressionSyntax
}

type FinallyClauseSyntax {
  block: BlockSyntax
}

type CompilationUnitSyntax {
  externs: List<ExternAliasDirectiveSyntax>
  usings: List<UsingDirectiveSyntax>
  attributeLists: List<AttributeListSyntax>
  members: List<MemberDeclarationSyntax>
}

type ExternAliasDirectiveSyntax {

}

type UsingDirectiveSyntax {
  globalKeyword: Option<SyntaxToken>
  staticKeyword: Option<SyntaxToken>
  unsafeKeyword: Option<SyntaxToken>
  alias_: Option<NameEqualsSyntax>
  namespaceOrType: TypeSyntax
}

union MemberDeclarationSyntax {
  GlobalStatementSyntax { _0: GlobalStatementSyntax }
  BaseNamespaceDeclarationSyntax { _0: BaseNamespaceDeclarationSyntax }
  BaseTypeDeclarationSyntax { _0: BaseTypeDeclarationSyntax }
  DelegateDeclarationSyntax { _0: DelegateDeclarationSyntax }
  EnumMemberDeclarationSyntax { _0: EnumMemberDeclarationSyntax }
  BaseFieldDeclarationSyntax { _0: BaseFieldDeclarationSyntax }
  BaseMethodDeclarationSyntax { _0: BaseMethodDeclarationSyntax }
  BasePropertyDeclarationSyntax { _0: BasePropertyDeclarationSyntax }
  IncompleteMemberSyntax { _0: IncompleteMemberSyntax }
}

union BaseNamespaceDeclarationSyntax {
  NamespaceDeclarationSyntax { _0: NamespaceDeclarationSyntax }
  FileScopedNamespaceDeclarationSyntax { _0: FileScopedNamespaceDeclarationSyntax }
}

type NamespaceDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  name: NameSyntax
  externs: List<ExternAliasDirectiveSyntax>
  usings: List<UsingDirectiveSyntax>
  members: List<MemberDeclarationSyntax>
  semicolonToken: Option<SyntaxToken>
}

type FileScopedNamespaceDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  name: NameSyntax
  externs: List<ExternAliasDirectiveSyntax>
  usings: List<UsingDirectiveSyntax>
  members: List<MemberDeclarationSyntax>
}

type AttributeListSyntax {
  target: Option<AttributeTargetSpecifierSyntax>
  attributes: List<AttributeSyntax>
}

type AttributeTargetSpecifierSyntax {
  identifier: SyntaxToken
}

type AttributeSyntax {
  name: NameSyntax
  argumentList: Option<AttributeArgumentListSyntax>
}

type AttributeArgumentListSyntax {
  arguments: List<AttributeArgumentSyntax>
}

type AttributeArgumentSyntax {
  nameEquals: Option<NameEqualsSyntax>
  nameColon: Option<NameColonSyntax>
  expression: ExpressionSyntax
}

type NameEqualsSyntax {
  name: IdentifierNameSyntax
}

type TypeParameterListSyntax {
  parameters: List<TypeParameterSyntax>
}

type TypeParameterSyntax {
  attributeLists: List<AttributeListSyntax>
  varianceKeyword: Option<TypeParameterSyntaxVarianceKeyword>
}

union BaseTypeDeclarationSyntax {
  TypeDeclarationSyntax { _0: TypeDeclarationSyntax }
  EnumDeclarationSyntax { _0: EnumDeclarationSyntax }
}

union TypeDeclarationSyntax {
  ClassDeclarationSyntax { _0: ClassDeclarationSyntax }
  StructDeclarationSyntax { _0: StructDeclarationSyntax }
  UnionDeclarationSyntax { _0: UnionDeclarationSyntax }
  InterfaceDeclarationSyntax { _0: InterfaceDeclarationSyntax }
  RecordDeclarationSyntax { _0: RecordDeclarationSyntax }
  ExtensionBlockDeclarationSyntax { _0: ExtensionBlockDeclarationSyntax }
}

type ClassDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: Option<ParameterListSyntax>
  baseList: Option<BaseListSyntax>
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<MemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type StructDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: Option<ParameterListSyntax>
  baseList: Option<BaseListSyntax>
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<MemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type UnionDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: Option<ParameterListSyntax>
  baseList: Option<BaseListSyntax>
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<MemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type InterfaceDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: Option<ParameterListSyntax>
  baseList: Option<BaseListSyntax>
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<MemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type RecordDeclarationSyntax {
  kind: RecordDeclarationSyntaxKind
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  keyword: SyntaxToken
  classOrStructKeyword: Option<RecordDeclarationSyntaxClassOrStructKeyword>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: Option<ParameterListSyntax>
  baseList: Option<BaseListSyntax>
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<MemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type EnumDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  baseList: Option<BaseListSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<EnumMemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type DelegateDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  returnType: TypeSyntax
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: ParameterListSyntax
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
}

type EnumMemberDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  equalsValue: Option<EqualsValueClauseSyntax>
}

type ExtensionBlockDeclarationSyntax {
  identifier: Option<SyntaxToken>
  baseList: Option<BaseListSyntax>
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: Option<ParameterListSyntax>
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  openBraceToken: Option<SyntaxToken>
  members: List<MemberDeclarationSyntax>
  closeBraceToken: Option<SyntaxToken>
  semicolonToken: Option<SyntaxToken>
}

type BaseListSyntax {
  types: List<BaseTypeSyntax>
}

union BaseTypeSyntax {
  SimpleBaseTypeSyntax { _0: SimpleBaseTypeSyntax }
  PrimaryConstructorBaseTypeSyntax { _0: PrimaryConstructorBaseTypeSyntax }
}

type SimpleBaseTypeSyntax {
  type_: TypeSyntax
}

type PrimaryConstructorBaseTypeSyntax {
  type_: TypeSyntax
  argumentList: ArgumentListSyntax
}

type TypeParameterConstraintClauseSyntax {
  name: IdentifierNameSyntax
  constraints: List<TypeParameterConstraintSyntax>
}

union TypeParameterConstraintSyntax {
  ConstructorConstraintSyntax { _0: ConstructorConstraintSyntax }
  ClassOrStructConstraintSyntax { _0: ClassOrStructConstraintSyntax }
  TypeConstraintSyntax { _0: TypeConstraintSyntax }
  DefaultConstraintSyntax { _0: DefaultConstraintSyntax }
  AllowsConstraintClauseSyntax { _0: AllowsConstraintClauseSyntax }
}

type ConstructorConstraintSyntax {

}

type ClassOrStructConstraintSyntax {
  kind: ClassOrStructConstraintSyntaxKind
  questionToken: Option<SyntaxToken>
}

type TypeConstraintSyntax {
  type_: TypeSyntax
}

type DefaultConstraintSyntax {

}

type AllowsConstraintClauseSyntax {
  constraints: List<AllowsConstraintSyntax>
}

union AllowsConstraintSyntax {
  RefStructConstraintSyntax { _0: RefStructConstraintSyntax }
}

type RefStructConstraintSyntax {

}

union BaseFieldDeclarationSyntax {
  FieldDeclarationSyntax { _0: FieldDeclarationSyntax }
  EventFieldDeclarationSyntax { _0: EventFieldDeclarationSyntax }
}

type FieldDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  declaration: VariableDeclarationSyntax
}

type EventFieldDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  declaration: VariableDeclarationSyntax
}

type ExplicitInterfaceSpecifierSyntax {
  name: NameSyntax
}

union BaseMethodDeclarationSyntax {
  MethodDeclarationSyntax { _0: MethodDeclarationSyntax }
  OperatorDeclarationSyntax { _0: OperatorDeclarationSyntax }
  ConversionOperatorDeclarationSyntax { _0: ConversionOperatorDeclarationSyntax }
  ConstructorDeclarationSyntax { _0: ConstructorDeclarationSyntax }
  DestructorDeclarationSyntax { _0: DestructorDeclarationSyntax }
}

type MethodDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  returnType: TypeSyntax
  explicitInterfaceSpecifier: Option<ExplicitInterfaceSpecifierSyntax>
  typeParameterList: Option<TypeParameterListSyntax>
  parameterList: ParameterListSyntax
  constraintClauses: List<TypeParameterConstraintClauseSyntax>
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type OperatorDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  returnType: TypeSyntax
  explicitInterfaceSpecifier: Option<ExplicitInterfaceSpecifierSyntax>
  checkedKeyword: Option<SyntaxToken>
  operatorToken: OperatorDeclarationSyntaxOperatorToken
  parameterList: ParameterListSyntax
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type ConversionOperatorDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  implicitOrExplicitKeyword: ConversionOperatorDeclarationSyntaxImplicitOrExplicitKeyword
  explicitInterfaceSpecifier: Option<ExplicitInterfaceSpecifierSyntax>
  checkedKeyword: Option<SyntaxToken>
  type_: TypeSyntax
  parameterList: ParameterListSyntax
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type ConstructorDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  parameterList: ParameterListSyntax
  initializer: Option<ConstructorInitializerSyntax>
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type ConstructorInitializerSyntax {
  kind: ConstructorInitializerSyntaxKind
  argumentList: ArgumentListSyntax
}

type DestructorDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  parameterList: ParameterListSyntax
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

union BasePropertyDeclarationSyntax {
  PropertyDeclarationSyntax { _0: PropertyDeclarationSyntax }
  EventDeclarationSyntax { _0: EventDeclarationSyntax }
  IndexerDeclarationSyntax { _0: IndexerDeclarationSyntax }
}

type PropertyDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  type_: TypeSyntax
  explicitInterfaceSpecifier: Option<ExplicitInterfaceSpecifierSyntax>
  accessorList: Option<AccessorListSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  initializer: Option<EqualsValueClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type ArrowExpressionClauseSyntax {
  expression: ExpressionSyntax
}

type EventDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  type_: TypeSyntax
  explicitInterfaceSpecifier: Option<ExplicitInterfaceSpecifierSyntax>
  accessorList: Option<AccessorListSyntax>
  semicolonToken: Option<SyntaxToken>
}

type IndexerDeclarationSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  type_: TypeSyntax
  explicitInterfaceSpecifier: Option<ExplicitInterfaceSpecifierSyntax>
  parameterList: BracketedParameterListSyntax
  accessorList: Option<AccessorListSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

type AccessorListSyntax {
  accessors: List<AccessorDeclarationSyntax>
}

type AccessorDeclarationSyntax {
  kind: AccessorDeclarationSyntaxKind
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  body: Option<BlockSyntax>
  expressionBody: Option<ArrowExpressionClauseSyntax>
  semicolonToken: Option<SyntaxToken>
}

union BaseParameterListSyntax {
  ParameterListSyntax { _0: ParameterListSyntax }
  BracketedParameterListSyntax { _0: BracketedParameterListSyntax }
}

type ParameterListSyntax {
  parameters: List<ParameterSyntax>
}

type BracketedParameterListSyntax {
  parameters: List<ParameterSyntax>
}

union BaseParameterSyntax {
  ParameterSyntax { _0: ParameterSyntax }
  FunctionPointerParameterSyntax { _0: FunctionPointerParameterSyntax }
}

type ParameterSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  type_: Option<TypeSyntax>
  identifier: Option<ParameterSyntaxIdentifier>
  default: Option<EqualsValueClauseSyntax>
}

type FunctionPointerParameterSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  type_: TypeSyntax
}

type IncompleteMemberSyntax {
  attributeLists: List<AttributeListSyntax>
  modifiers: List<SyntaxToken>
  type_: Option<TypeSyntax>
}

type SkippedTokensTriviaSyntax {
  tokens: List<SyntaxToken>
}

type DocumentationCommentTriviaSyntax {
  kind: DocumentationCommentTriviaSyntaxKind
  content: List<XmlNodeSyntax>
}

union CrefSyntax {
  TypeCrefSyntax { _0: TypeCrefSyntax }
  QualifiedCrefSyntax { _0: QualifiedCrefSyntax }
  MemberCrefSyntax { _0: MemberCrefSyntax }
}

type TypeCrefSyntax {
  type_: TypeSyntax
}

type QualifiedCrefSyntax {
  container: TypeSyntax
  member: MemberCrefSyntax
}

union MemberCrefSyntax {
  NameMemberCrefSyntax { _0: NameMemberCrefSyntax }
  ExtensionMemberCrefSyntax { _0: ExtensionMemberCrefSyntax }
  IndexerMemberCrefSyntax { _0: IndexerMemberCrefSyntax }
  OperatorMemberCrefSyntax { _0: OperatorMemberCrefSyntax }
  ConversionOperatorMemberCrefSyntax { _0: ConversionOperatorMemberCrefSyntax }
}

type NameMemberCrefSyntax {
  name: TypeSyntax
  parameters: Option<CrefParameterListSyntax>
}

type ExtensionMemberCrefSyntax {
  typeArgumentList: Option<TypeArgumentListSyntax>
  parameters: CrefParameterListSyntax
  member: MemberCrefSyntax
}

type IndexerMemberCrefSyntax {
  parameters: Option<CrefBracketedParameterListSyntax>
}

type OperatorMemberCrefSyntax {
  checkedKeyword: Option<SyntaxToken>
  operatorToken: OperatorMemberCrefSyntaxOperatorToken
  parameters: Option<CrefParameterListSyntax>
}

type ConversionOperatorMemberCrefSyntax {
  implicitOrExplicitKeyword: ConversionOperatorMemberCrefSyntaxImplicitOrExplicitKeyword
  checkedKeyword: Option<SyntaxToken>
  type_: TypeSyntax
  parameters: Option<CrefParameterListSyntax>
}

union BaseCrefParameterListSyntax {
  CrefParameterListSyntax { _0: CrefParameterListSyntax }
  CrefBracketedParameterListSyntax { _0: CrefBracketedParameterListSyntax }
}

type CrefParameterListSyntax {
  parameters: List<CrefParameterSyntax>
}

type CrefBracketedParameterListSyntax {
  parameters: List<CrefParameterSyntax>
}

type CrefParameterSyntax {
  refKindKeyword: Option<CrefParameterSyntaxRefKindKeyword>
  readOnlyKeyword: Option<SyntaxToken>
  type_: TypeSyntax
}

union XmlNodeSyntax {
  XmlElementSyntax { _0: XmlElementSyntax }
  XmlEmptyElementSyntax { _0: XmlEmptyElementSyntax }
  XmlTextSyntax { _0: XmlTextSyntax }
  XmlCDataSectionSyntax { _0: XmlCDataSectionSyntax }
  XmlProcessingInstructionSyntax { _0: XmlProcessingInstructionSyntax }
  XmlCommentSyntax { _0: XmlCommentSyntax }
}

type XmlElementSyntax {
  startTag: XmlElementStartTagSyntax
  content: List<XmlNodeSyntax>
  endTag: XmlElementEndTagSyntax
}

type XmlElementStartTagSyntax {
  name: XmlNameSyntax
  attributes: List<XmlAttributeSyntax>
}

type XmlElementEndTagSyntax {
  name: XmlNameSyntax
}

type XmlEmptyElementSyntax {
  name: XmlNameSyntax
  attributes: List<XmlAttributeSyntax>
}

type XmlNameSyntax {
  prefix: Option<XmlPrefixSyntax>
}

type XmlPrefixSyntax {

}

union XmlAttributeSyntax {
  XmlTextAttributeSyntax { _0: XmlTextAttributeSyntax }
  XmlCrefAttributeSyntax { _0: XmlCrefAttributeSyntax }
  XmlNameAttributeSyntax { _0: XmlNameAttributeSyntax }
}

type XmlTextAttributeSyntax {
  name: XmlNameSyntax
  startQuoteToken: XmlTextAttributeSyntaxStartQuoteToken
  textTokens: List<SyntaxToken>
  endQuoteToken: XmlTextAttributeSyntaxEndQuoteToken
}

type XmlCrefAttributeSyntax {
  name: XmlNameSyntax
  startQuoteToken: XmlCrefAttributeSyntaxStartQuoteToken
  cref: CrefSyntax
  endQuoteToken: XmlCrefAttributeSyntaxEndQuoteToken
}

type XmlNameAttributeSyntax {
  name: XmlNameSyntax
  startQuoteToken: XmlNameAttributeSyntaxStartQuoteToken
  identifier: IdentifierNameSyntax
  endQuoteToken: XmlNameAttributeSyntaxEndQuoteToken
}

type XmlTextSyntax {
  textTokens: List<SyntaxToken>
}

type XmlCDataSectionSyntax {
  textTokens: List<SyntaxToken>
}

type XmlProcessingInstructionSyntax {
  name: XmlNameSyntax
  textTokens: List<SyntaxToken>
}

type XmlCommentSyntax {
  textTokens: List<SyntaxToken>
}

union DirectiveTriviaSyntax {
  BranchingDirectiveTriviaSyntax { _0: BranchingDirectiveTriviaSyntax }
  EndIfDirectiveTriviaSyntax { _0: EndIfDirectiveTriviaSyntax }
  RegionDirectiveTriviaSyntax { _0: RegionDirectiveTriviaSyntax }
  EndRegionDirectiveTriviaSyntax { _0: EndRegionDirectiveTriviaSyntax }
  ErrorDirectiveTriviaSyntax { _0: ErrorDirectiveTriviaSyntax }
  WarningDirectiveTriviaSyntax { _0: WarningDirectiveTriviaSyntax }
  BadDirectiveTriviaSyntax { _0: BadDirectiveTriviaSyntax }
  DefineDirectiveTriviaSyntax { _0: DefineDirectiveTriviaSyntax }
  UndefDirectiveTriviaSyntax { _0: UndefDirectiveTriviaSyntax }
  LineOrSpanDirectiveTriviaSyntax { _0: LineOrSpanDirectiveTriviaSyntax }
  PragmaWarningDirectiveTriviaSyntax { _0: PragmaWarningDirectiveTriviaSyntax }
  PragmaChecksumDirectiveTriviaSyntax { _0: PragmaChecksumDirectiveTriviaSyntax }
  ReferenceDirectiveTriviaSyntax { _0: ReferenceDirectiveTriviaSyntax }
  LoadDirectiveTriviaSyntax { _0: LoadDirectiveTriviaSyntax }
  ShebangDirectiveTriviaSyntax { _0: ShebangDirectiveTriviaSyntax }
  IgnoredDirectiveTriviaSyntax { _0: IgnoredDirectiveTriviaSyntax }
  NullableDirectiveTriviaSyntax { _0: NullableDirectiveTriviaSyntax }
}

union BranchingDirectiveTriviaSyntax {
  ConditionalDirectiveTriviaSyntax { _0: ConditionalDirectiveTriviaSyntax }
  ElseDirectiveTriviaSyntax { _0: ElseDirectiveTriviaSyntax }
}

union ConditionalDirectiveTriviaSyntax {
  IfDirectiveTriviaSyntax { _0: IfDirectiveTriviaSyntax }
  ElifDirectiveTriviaSyntax { _0: ElifDirectiveTriviaSyntax }
}

type IfDirectiveTriviaSyntax {
  condition: ExpressionSyntax
  isActive: Bool
  branchTaken: Bool
  conditionValue: Bool
}

type ElifDirectiveTriviaSyntax {
  condition: ExpressionSyntax
  isActive: Bool
  branchTaken: Bool
  conditionValue: Bool
}

type ElseDirectiveTriviaSyntax {
  isActive: Bool
  branchTaken: Bool
}

type EndIfDirectiveTriviaSyntax {
  isActive: Bool
}

type RegionDirectiveTriviaSyntax {
  isActive: Bool
}

type EndRegionDirectiveTriviaSyntax {
  isActive: Bool
}

type ErrorDirectiveTriviaSyntax {
  isActive: Bool
}

type WarningDirectiveTriviaSyntax {
  isActive: Bool
}

type BadDirectiveTriviaSyntax {
  identifier: SyntaxToken
  isActive: Bool
}

type DefineDirectiveTriviaSyntax {
  isActive: Bool
}

type UndefDirectiveTriviaSyntax {
  isActive: Bool
}

union LineOrSpanDirectiveTriviaSyntax {
  LineDirectiveTriviaSyntax { _0: LineDirectiveTriviaSyntax }
  LineSpanDirectiveTriviaSyntax { _0: LineSpanDirectiveTriviaSyntax }
}

type LineDirectiveTriviaSyntax {
  line: LineDirectiveTriviaSyntaxLine
  file: Option<SyntaxToken>
  isActive: Bool
}

type LineDirectivePositionSyntax {

}

type LineSpanDirectiveTriviaSyntax {
  start: LineDirectivePositionSyntax
  end: LineDirectivePositionSyntax
  characterOffset: Option<SyntaxToken>
  isActive: Bool
}

type PragmaWarningDirectiveTriviaSyntax {
  disableOrRestoreKeyword: PragmaWarningDirectiveTriviaSyntaxDisableOrRestoreKeyword
  errorCodes: List<ExpressionSyntax>
  isActive: Bool
}

type PragmaChecksumDirectiveTriviaSyntax {
  isActive: Bool
}

type ReferenceDirectiveTriviaSyntax {
  isActive: Bool
}

type LoadDirectiveTriviaSyntax {
  isActive: Bool
}

type ShebangDirectiveTriviaSyntax {
  isActive: Bool
}

type IgnoredDirectiveTriviaSyntax {
  content: Option<SyntaxToken>
  isActive: Bool
}

type NullableDirectiveTriviaSyntax {
  settingToken: NullableDirectiveTriviaSyntaxSettingToken
  targetToken: Option<NullableDirectiveTriviaSyntaxTargetToken>
  isActive: Bool
}

union IdentifierNameSyntaxIdentifier {
  IdentifierToken
  GlobalKeyword
}

union PredefinedTypeSyntaxKeyword {
  BoolKeyword
  ByteKeyword
  SByteKeyword
  IntKeyword
  UIntKeyword
  ShortKeyword
  UShortKeyword
  LongKeyword
  ULongKeyword
  FloatKeyword
  DoubleKeyword
  DecimalKeyword
  StringKeyword
  CharKeyword
  ObjectKeyword
  VoidKeyword
}

union FunctionPointerCallingConventionSyntaxManagedOrUnmanagedKeyword {
  ManagedKeyword
  UnmanagedKeyword
}

union PrefixUnaryExpressionSyntaxKind {
  UnaryPlusExpression
  UnaryMinusExpression
  BitwiseNotExpression
  LogicalNotExpression
  PreIncrementExpression
  PreDecrementExpression
  AddressOfExpression
  PointerIndirectionExpression
  IndexExpression
}

union PostfixUnaryExpressionSyntaxKind {
  PostIncrementExpression
  PostDecrementExpression
  SuppressNullableWarningExpression
}

union MemberAccessExpressionSyntaxKind {
  SimpleMemberAccessExpression
  PointerMemberAccessExpression
}

union BinaryExpressionSyntaxKind {
  AddExpression
  SubtractExpression
  MultiplyExpression
  DivideExpression
  ModuloExpression
  LeftShiftExpression
  RightShiftExpression
  UnsignedRightShiftExpression
  LogicalOrExpression
  LogicalAndExpression
  BitwiseOrExpression
  BitwiseAndExpression
  ExclusiveOrExpression
  EqualsExpression
  NotEqualsExpression
  LessThanExpression
  LessThanOrEqualExpression
  GreaterThanExpression
  GreaterThanOrEqualExpression
  IsExpression
  AsExpression
  CoalesceExpression
}

union AssignmentExpressionSyntaxKind {
  SimpleAssignmentExpression
  AddAssignmentExpression
  SubtractAssignmentExpression
  MultiplyAssignmentExpression
  DivideAssignmentExpression
  ModuloAssignmentExpression
  AndAssignmentExpression
  ExclusiveOrAssignmentExpression
  OrAssignmentExpression
  LeftShiftAssignmentExpression
  RightShiftAssignmentExpression
  UnsignedRightShiftAssignmentExpression
  CoalesceAssignmentExpression
}

union LiteralExpressionSyntaxKind {
  ArgListExpression
  NumericLiteralExpression
  StringLiteralExpression
  Utf8StringLiteralExpression
  CharacterLiteralExpression
  TrueLiteralExpression
  FalseLiteralExpression
  NullLiteralExpression
  DefaultLiteralExpression
}

union LiteralExpressionSyntaxToken {
  ArgListKeyword
  NumericLiteralToken
  StringLiteralToken
  Utf8StringLiteralToken
  MultiLineRawStringLiteralToken
  Utf8MultiLineRawStringLiteralToken
  SingleLineRawStringLiteralToken
  Utf8SingleLineRawStringLiteralToken
  CharacterLiteralToken
  TrueKeyword
  FalseKeyword
  NullKeyword
  DefaultKeyword
}

union CheckedExpressionSyntaxKind {
  CheckedExpression
  UncheckedExpression
}

union ArgumentSyntaxRefKindKeyword {
  RefKeyword
  OutKeyword
  InKeyword
}

union InitializerExpressionSyntaxKind {
  ObjectInitializerExpression
  CollectionInitializerExpression
  ArrayInitializerExpression
  ComplexElementInitializerExpression
  WithInitializerExpression
}

union OrderingSyntaxKind {
  AscendingOrdering
  DescendingOrdering
}

union OrderingSyntaxAscendingOrDescendingKeyword {
  AscendingKeyword
  DescendingKeyword
}

union InterpolatedStringExpressionSyntaxStringStartToken {
  InterpolatedStringStartToken
  InterpolatedVerbatimStringStartToken
  InterpolatedSingleLineRawStringStartToken
  InterpolatedMultiLineRawStringStartToken
}

union InterpolatedStringExpressionSyntaxStringEndToken {
  InterpolatedStringEndToken
  InterpolatedStringEndToken
  InterpolatedRawStringEndToken
  InterpolatedRawStringEndToken
}

union RelationalPatternSyntaxOperatorToken {
  EqualsEqualsToken
  ExclamationEqualsToken
  LessThanToken
  LessThanEqualsToken
  GreaterThanToken
  GreaterThanEqualsToken
}

union BinaryPatternSyntaxKind {
  OrPattern
  AndPattern
}

union GotoStatementSyntaxKind {
  GotoStatement
  GotoCaseStatement
  GotoDefaultStatement
}

union GotoStatementSyntaxCaseOrDefaultKeyword {
  CaseKeyword
  DefaultKeyword
}

union YieldStatementSyntaxKind {
  YieldReturnStatement
  YieldBreakStatement
}

union CheckedStatementSyntaxKind {
  CheckedStatement
  UncheckedStatement
}

union TypeParameterSyntaxVarianceKeyword {
  InKeyword
  OutKeyword
}

union RecordDeclarationSyntaxKind {
  RecordDeclaration
  RecordStructDeclaration
}

union RecordDeclarationSyntaxClassOrStructKeyword {
  ClassKeyword
  StructKeyword
}

union ClassOrStructConstraintSyntaxKind {
  ClassConstraint
  StructConstraint
}

union OperatorDeclarationSyntaxOperatorToken {
  PlusToken
  MinusToken
  ExclamationToken
  TildeToken
  PlusPlusToken
  MinusMinusToken
  AsteriskToken
  SlashToken
  PercentToken
  LessThanLessThanToken
  GreaterThanGreaterThanToken
  GreaterThanGreaterThanGreaterThanToken
  BarToken
  AmpersandToken
  CaretToken
  EqualsEqualsToken
  ExclamationEqualsToken
  LessThanToken
  LessThanEqualsToken
  GreaterThanToken
  GreaterThanEqualsToken
  FalseKeyword
  TrueKeyword
  IsKeyword
  PlusEqualsToken
  MinusEqualsToken
  AsteriskEqualsToken
  SlashEqualsToken
  PercentEqualsToken
  AmpersandEqualsToken
  BarEqualsToken
  CaretEqualsToken
  LessThanLessThanEqualsToken
  GreaterThanGreaterThanEqualsToken
  GreaterThanGreaterThanGreaterThanEqualsToken
}

union ConversionOperatorDeclarationSyntaxImplicitOrExplicitKeyword {
  ImplicitKeyword
  ExplicitKeyword
}

union ConstructorInitializerSyntaxKind {
  BaseConstructorInitializer
  ThisConstructorInitializer
}

union AccessorDeclarationSyntaxKind {
  GetAccessorDeclaration
  SetAccessorDeclaration
  InitAccessorDeclaration
  AddAccessorDeclaration
  RemoveAccessorDeclaration
  UnknownAccessorDeclaration
}

union ParameterSyntaxIdentifier {
  IdentifierToken
  ArgListKeyword
}

union DocumentationCommentTriviaSyntaxKind {
  SingleLineDocumentationCommentTrivia
  MultiLineDocumentationCommentTrivia
}

union OperatorMemberCrefSyntaxOperatorToken {
  PlusToken
  MinusToken
  ExclamationToken
  TildeToken
  PlusPlusToken
  MinusMinusToken
  AsteriskToken
  SlashToken
  PercentToken
  LessThanLessThanToken
  GreaterThanGreaterThanToken
  GreaterThanGreaterThanGreaterThanToken
  BarToken
  AmpersandToken
  CaretToken
  EqualsEqualsToken
  ExclamationEqualsToken
  LessThanToken
  LessThanEqualsToken
  GreaterThanToken
  GreaterThanEqualsToken
  FalseKeyword
  TrueKeyword
  PlusEqualsToken
  MinusEqualsToken
  AsteriskEqualsToken
  SlashEqualsToken
  PercentEqualsToken
  AmpersandEqualsToken
  BarEqualsToken
  CaretEqualsToken
  LessThanLessThanEqualsToken
  GreaterThanGreaterThanEqualsToken
  GreaterThanGreaterThanGreaterThanEqualsToken
}

union ConversionOperatorMemberCrefSyntaxImplicitOrExplicitKeyword {
  ImplicitKeyword
  ExplicitKeyword
}

union CrefParameterSyntaxRefKindKeyword {
  RefKeyword
  OutKeyword
  InKeyword
}

union XmlTextAttributeSyntaxStartQuoteToken {
  SingleQuoteToken
  DoubleQuoteToken
}

union XmlTextAttributeSyntaxEndQuoteToken {
  SingleQuoteToken
  DoubleQuoteToken
}

union XmlCrefAttributeSyntaxStartQuoteToken {
  SingleQuoteToken
  DoubleQuoteToken
}

union XmlCrefAttributeSyntaxEndQuoteToken {
  SingleQuoteToken
  DoubleQuoteToken
}

union XmlNameAttributeSyntaxStartQuoteToken {
  SingleQuoteToken
  DoubleQuoteToken
}

union XmlNameAttributeSyntaxEndQuoteToken {
  SingleQuoteToken
  DoubleQuoteToken
}

union LineDirectiveTriviaSyntaxLine {
  NumericLiteralToken
  DefaultKeyword
  HiddenKeyword
}

union PragmaWarningDirectiveTriviaSyntaxDisableOrRestoreKeyword {
  DisableKeyword
  RestoreKeyword
}

union NullableDirectiveTriviaSyntaxSettingToken {
  EnableKeyword
  DisableKeyword
  RestoreKeyword
}

union NullableDirectiveTriviaSyntaxTargetToken {
  WarningsKeyword
  AnnotationsKeyword
}
