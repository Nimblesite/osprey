# The TypeScript 6.0.3 compiler's AST, read from its own typescript.d.ts with its own checker.
# Source: https://github.com/microsoft/TypeScript (Apache-2.0, Copyright (c) Microsoft Corporation).
# TypeScript 7 is a native port that ships no JavaScript API; 6.0 is the last release with one.
# Generated; do not edit.
typeDiagram

# A token whose kind its field names (`questionToken`, an operator).
alias Token = String

type Identifier {
  escapedText: __String
  text: String
}

type QualifiedName {
  left: EntityName
  right: Identifier
}

type ComputedPropertyName {
  parent: Declaration
  expression: Expression
}

type PrivateIdentifier {
  escapedText: __String
  text: String
}

type Decorator {
  parent: NamedDeclaration
  expression: LeftHandSideExpression
}

type TypeParameterDeclaration {
  parent: TypeParameterDeclarationParent
  modifiers: Option<List<Modifier>>
  name: Identifier
  constraint: Option<TypeNode>
  default: Option<TypeNode>
  expression: Option<Expression>
}

type CallSignatureDeclaration {
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
  questionToken: Option<Token>
}

type ConstructSignatureDeclaration {
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
  questionToken: Option<Token>
}

type VariableDeclaration {
  parent: VariableDeclarationParent
  name: BindingName
  exclamationToken: Option<Token>
  type_: Option<TypeNode>
  initializer: Option<Expression>
}

type VariableDeclarationList {
  parent: VariableDeclarationListParent
  declarations: List<VariableDeclaration>
}

type ParameterDeclaration {
  parent: SignatureDeclaration
  modifiers: Option<List<ModifierLike>>
  dotDotDotToken: Option<Token>
  name: BindingName
  questionToken: Option<Token>
  type_: Option<TypeNode>
  initializer: Option<Expression>
}

type BindingElement {
  parent: BindingPattern
  propertyName: Option<PropertyName>
  dotDotDotToken: Option<Token>
  name: BindingName
  initializer: Option<Expression>
}

type PropertySignature {
  parent: PropertySignatureParent
  modifiers: Option<List<Modifier>>
  name: PropertyName
  questionToken: Option<Token>
  type_: Option<TypeNode>
}

type PropertyDeclaration {
  parent: ClassLikeDeclaration
  modifiers: Option<List<ModifierLike>>
  name: PropertyName
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  type_: Option<TypeNode>
  initializer: Option<Expression>
}

type PropertyAssignment {
  parent: ObjectLiteralExpression
  name: PropertyName
  initializer: Expression
}

type ShorthandPropertyAssignment {
  parent: ObjectLiteralExpression
  name: Identifier
  equalsToken: Option<Token>
  objectAssignmentInitializer: Option<Expression>
}

type SpreadAssignment {
  parent: ObjectLiteralExpression
  expression: Expression
  name: Option<PropertyName>
}

type ObjectBindingPattern {
  parent: ObjectBindingPatternParent
  elements: List<BindingElement>
}

type ArrayBindingPattern {
  parent: ArrayBindingPatternParent
  elements: List<ArrayBindingElement>
}

type FunctionDeclaration {
  modifiers: Option<List<ModifierLike>>
  name: Option<Identifier>
  body: Option<Block>
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type MethodSignature {
  parent: MethodSignatureParent
  modifiers: Option<List<Modifier>>
  name: PropertyName
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
  questionToken: Option<Token>
}

type MethodDeclaration {
  parent: MethodDeclarationParent
  modifiers: Option<List<ModifierLike>>
  name: PropertyName
  body: Option<Block>
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type ConstructorDeclaration {
  parent: ClassLikeDeclaration
  modifiers: Option<List<ModifierLike>>
  body: Option<Block>
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type SemicolonClassElement {
  parent: ClassLikeDeclaration
  name: Option<PropertyName>
}

type GetAccessorDeclaration {
  parent: GetAccessorDeclarationParent
  modifiers: Option<List<ModifierLike>>
  name: PropertyName
  body: Option<Block>
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type SetAccessorDeclaration {
  parent: SetAccessorDeclarationParent
  modifiers: Option<List<ModifierLike>>
  name: PropertyName
  body: Option<Block>
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type IndexSignatureDeclaration {
  parent: ObjectTypeDeclaration
  modifiers: Option<List<ModifierLike>>
  type_: TypeNode
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  questionToken: Option<Token>
}

type ClassStaticBlockDeclaration {
  parent: ClassStaticBlockDeclarationParent
  body: Block
  name: Option<PropertyName>
}

type KeywordTypeNode {
}

type ImportTypeAssertionContainer {
  parent: ImportTypeNode
  assertClause: ImportAttributes
  multiLine: Option<Bool>
}

type ImportTypeNode {
  isTypeOf: Bool
  argument: TypeNode
  assertions: Option<ImportTypeAssertionContainer>
  attributes: Option<ImportAttributes>
  qualifier: Option<EntityName>
  typeArguments: Option<List<TypeNode>>
}

type ThisTypeNode {
}

type FunctionTypeNode {
  type_: TypeNode
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
}

type ConstructorTypeNode {
  modifiers: Option<List<Modifier>>
  type_: TypeNode
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
}

type TypeReferenceNode {
  typeName: EntityName
  typeArguments: Option<List<TypeNode>>
}

type TypePredicateNode {
  parent: TypePredicateNodeParent
  assertsModifier: Option<Token>
  parameterName: TypePredicateNodeParameterName
  type_: Option<TypeNode>
}

type TypeQueryNode {
  exprName: EntityName
  typeArguments: Option<List<TypeNode>>
}

type TypeLiteralNode {
  members: List<TypeElement>
}

type ArrayTypeNode {
  elementType: TypeNode
}

type TupleTypeNode {
  elements: List<TupleTypeNodeElements>
}

type NamedTupleMember {
  dotDotDotToken: Option<Token>
  name: Identifier
  questionToken: Option<Token>
  type_: TypeNode
}

type OptionalTypeNode {
  type_: TypeNode
}

type RestTypeNode {
  type_: TypeNode
}

type UnionTypeNode {
  types: List<TypeNode>
}

type IntersectionTypeNode {
  types: List<TypeNode>
}

type ConditionalTypeNode {
  checkType: TypeNode
  extendsType: TypeNode
  trueType: TypeNode
  falseType: TypeNode
}

type InferTypeNode {
  typeParameter: TypeParameterDeclaration
}

type ParenthesizedTypeNode {
  type_: TypeNode
}

type TypeOperatorNode {
  operator: TypeOperatorNodeOperator
  type_: TypeNode
}

type IndexedAccessTypeNode {
  objectType: TypeNode
  indexType: TypeNode
}

type MappedTypeNode {
  readonlyToken: Option<MappedTypeNodeReadonlyToken>
  typeParameter: TypeParameterDeclaration
  nameType: Option<TypeNode>
  questionToken: Option<MappedTypeNodeQuestionToken>
  type_: Option<TypeNode>
  members: Option<List<TypeElement>>
}

type LiteralTypeNode {
  literal: LiteralTypeNodeLiteral
}

type StringLiteral {
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type TemplateLiteralTypeNode {
  head: TemplateHead
  templateSpans: List<TemplateLiteralTypeSpan>
}

type TemplateLiteralTypeSpan {
  parent: TemplateLiteralTypeNode
  type_: TypeNode
  literal: TemplateLiteralTypeSpanLiteral
}

type OmittedExpression {
}

type PartiallyEmittedExpression {
  expression: Expression
}

type PrefixUnaryExpression {
  operator: PrefixUnaryOperator
  operand: UnaryExpression
}

type PostfixUnaryExpression {
  operand: LeftHandSideExpression
  operator: PostfixUnaryOperator
}

type NullLiteral {
}

type TrueLiteral {
}

type FalseLiteral {
}

type ThisExpression {
}

type SuperExpression {
}

type ImportExpression {
}

type DeleteExpression {
  expression: UnaryExpression
}

type TypeOfExpression {
  expression: UnaryExpression
}

type VoidExpression {
  expression: UnaryExpression
}

type AwaitExpression {
  expression: UnaryExpression
}

type YieldExpression {
  asteriskToken: Option<Token>
  expression: Option<Expression>
}

type SyntheticExpression {
  isSpread: Bool
  type_: Type
  tupleNameSource: Option<SyntheticExpressionTupleNameSource>
}

type BinaryExpression {
  left: Expression
  operatorToken: BinaryOperator
  right: Expression
}

type ConditionalExpression {
  condition: Expression
  whenTrue: Expression
  whenFalse: Expression
}

type FunctionExpression {
  modifiers: Option<List<Modifier>>
  name: Option<Identifier>
  body: Block
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type ArrowFunction {
  modifiers: Option<List<Modifier>>
  body: ConciseBody
  asteriskToken: Option<Token>
  questionToken: Option<Token>
  exclamationToken: Option<Token>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type RegularExpressionLiteral {
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type NoSubstitutionTemplateLiteral {
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
  rawText: Option<String>
}

type NumericLiteral {
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type BigIntLiteral {
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type TemplateHead {
  parent: TemplateHeadParent
  rawText: Option<String>
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type TemplateMiddle {
  parent: TemplateMiddleParent
  rawText: Option<String>
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type TemplateTail {
  parent: TemplateTailParent
  rawText: Option<String>
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type TemplateExpression {
  head: TemplateHead
  templateSpans: List<TemplateSpan>
}

type TemplateSpan {
  parent: TemplateExpression
  expression: Expression
  literal: TemplateSpanLiteral
}

type ParenthesizedExpression {
  expression: Expression
}

type ArrayLiteralExpression {
  elements: List<Expression>
}

type SpreadElement {
  parent: SpreadElementParent
  expression: Expression
}

type ObjectLiteralExpression {
  properties: List<ObjectLiteralElementLike>
}

type PropertyAccessExpression {
  expression: LeftHandSideExpression
  questionDotToken: Option<Token>
  name: MemberName
}

type ElementAccessExpression {
  expression: LeftHandSideExpression
  questionDotToken: Option<Token>
  argumentExpression: Expression
}

type CallExpression {
  expression: LeftHandSideExpression
  questionDotToken: Option<Token>
  typeArguments: Option<List<TypeNode>>
  arguments: List<Expression>
}

type ExpressionWithTypeArguments {
  expression: LeftHandSideExpression
  typeArguments: Option<List<TypeNode>>
}

type NewExpression {
  expression: LeftHandSideExpression
  typeArguments: Option<List<TypeNode>>
  arguments: Option<List<Expression>>
}

type TaggedTemplateExpression {
  tag: LeftHandSideExpression
  typeArguments: Option<List<TypeNode>>
  template: TemplateLiteral
}

type AsExpression {
  expression: Expression
  type_: TypeNode
}

type TypeAssertion {
  type_: TypeNode
  expression: UnaryExpression
}

type SatisfiesExpression {
  expression: Expression
  type_: TypeNode
}

type NonNullExpression {
  expression: Expression
}

type MetaProperty {
  keywordToken: MetaPropertyKeywordToken
  name: Identifier
}

type JsxElement {
  openingElement: JsxOpeningElement
  children: List<JsxChild>
  closingElement: JsxClosingElement
}

type JsxAttributes {
  properties: List<JsxAttributeLike>
  parent: JsxOpeningLikeElement
}

type JsxNamespacedName {
  name: Identifier
  namespace: Identifier
}

type JsxOpeningElement {
  parent: JsxElement
  tagName: JsxTagNameExpression
  typeArguments: Option<List<TypeNode>>
  attributes: JsxAttributes
}

type JsxSelfClosingElement {
  tagName: JsxTagNameExpression
  typeArguments: Option<List<TypeNode>>
  attributes: JsxAttributes
}

type JsxFragment {
  openingFragment: JsxOpeningFragment
  children: List<JsxChild>
  closingFragment: JsxClosingFragment
}

type JsxOpeningFragment {
  parent: JsxFragment
}

type JsxClosingFragment {
  parent: JsxFragment
}

type JsxAttribute {
  parent: JsxAttributes
  name: JsxAttributeName
  initializer: Option<JsxAttributeValue>
}

type JsxSpreadAttribute {
  parent: JsxAttributes
  expression: Expression
  name: Option<PropertyName>
}

type JsxClosingElement {
  parent: JsxElement
  tagName: JsxTagNameExpression
}

type JsxExpression {
  parent: JsxExpressionParent
  dotDotDotToken: Option<Token>
  expression: Option<Expression>
}

type JsxText {
  parent: JsxTextParent
  containsOnlyTriviaWhiteSpaces: Bool
  text: String
  isUnterminated: Option<Bool>
  hasExtendedUnicodeEscape: Option<Bool>
}

type NotEmittedStatement {
}

type NotEmittedTypeElement {
  name: Option<PropertyName>
  questionToken: Option<Token>
}

type CommaListExpression {
  elements: List<Expression>
}

type EmptyStatement {
}

type DebuggerStatement {
}

type MissingDeclaration {
  name: Option<Identifier>
}

type Block {
  statements: List<Statement>
}

type VariableStatement {
  modifiers: Option<List<ModifierLike>>
  declarationList: VariableDeclarationList
}

type ExpressionStatement {
  expression: Expression
}

type IfStatement {
  expression: Expression
  thenStatement: Statement
  elseStatement: Option<Statement>
}

type DoStatement {
  expression: Expression
  statement: Statement
}

type WhileStatement {
  expression: Expression
  statement: Statement
}

type ForStatement {
  initializer: Option<ForInitializer>
  condition: Option<Expression>
  incrementor: Option<Expression>
  statement: Statement
}

type ForInStatement {
  initializer: ForInitializer
  expression: Expression
  statement: Statement
}

type ForOfStatement {
  awaitModifier: Option<Token>
  initializer: ForInitializer
  expression: Expression
  statement: Statement
}

type BreakStatement {
  label: Option<Identifier>
}

type ContinueStatement {
  label: Option<Identifier>
}

type ReturnStatement {
  expression: Option<Expression>
}

type WithStatement {
  expression: Expression
  statement: Statement
}

type SwitchStatement {
  expression: Expression
  caseBlock: CaseBlock
  possiblyExhaustive: Option<Bool>
}

type CaseBlock {
  parent: SwitchStatement
  clauses: List<CaseOrDefaultClause>
}

type CaseClause {
  parent: CaseBlock
  expression: Expression
  statements: List<Statement>
}

type DefaultClause {
  parent: CaseBlock
  statements: List<Statement>
}

type LabeledStatement {
  label: Identifier
  statement: Statement
}

type ThrowStatement {
  expression: Expression
}

type TryStatement {
  tryBlock: Block
  catchClause: Option<CatchClause>
  finallyBlock: Option<Block>
}

type CatchClause {
  parent: TryStatement
  variableDeclaration: Option<VariableDeclaration>
  block: Block
}

type ClassDeclaration {
  modifiers: Option<List<ModifierLike>>
  name: Option<Identifier>
  typeParameters: Option<List<TypeParameterDeclaration>>
  heritageClauses: Option<List<HeritageClause>>
  members: List<ClassElement>
}

type ClassExpression {
  modifiers: Option<List<ModifierLike>>
  name: Option<Identifier>
  typeParameters: Option<List<TypeParameterDeclaration>>
  heritageClauses: Option<List<HeritageClause>>
  members: List<ClassElement>
}

type InterfaceDeclaration {
  modifiers: Option<List<ModifierLike>>
  name: Identifier
  typeParameters: Option<List<TypeParameterDeclaration>>
  heritageClauses: Option<List<HeritageClause>>
  members: List<TypeElement>
}

type HeritageClause {
  parent: HeritageClauseParent
  token: HeritageClauseToken
  types: List<ExpressionWithTypeArguments>
}

type TypeAliasDeclaration {
  modifiers: Option<List<ModifierLike>>
  name: Identifier
  typeParameters: Option<List<TypeParameterDeclaration>>
  type_: TypeNode
}

type EnumMember {
  parent: EnumDeclaration
  name: PropertyName
  initializer: Option<Expression>
}

type EnumDeclaration {
  modifiers: Option<List<ModifierLike>>
  name: Identifier
  members: List<EnumMember>
}

type ModuleDeclaration {
  parent: ModuleDeclarationParent
  modifiers: Option<List<ModifierLike>>
  name: ModuleName
  body: Option<ModuleDeclarationBody>
}

type ModuleBlock {
  parent: ModuleDeclaration
  statements: List<Statement>
}

type ImportEqualsDeclaration {
  parent: ImportEqualsDeclarationParent
  modifiers: Option<List<ModifierLike>>
  name: Identifier
  isTypeOnly: Bool
  moduleReference: ModuleReference
}

type ExternalModuleReference {
  parent: ImportEqualsDeclaration
  expression: Expression
}

type ImportDeclaration {
  parent: ImportDeclarationParent
  modifiers: Option<List<ModifierLike>>
  importClause: Option<ImportClause>
  moduleSpecifier: Expression
  assertClause: Option<ImportAttributes>
  attributes: Option<ImportAttributes>
}

type ImportClause {
  parent: ImportClauseParent
  isTypeOnly: Bool
  phaseModifier: Option<ImportPhaseModifierSyntaxKind>
  name: Option<Identifier>
  namedBindings: Option<NamedImportBindings>
}

type ImportAttribute {
  parent: ImportAttributes
  name: ImportAttributeName
  value: Expression
}

type ImportAttributes {
  token: ImportAttributesToken
  parent: ImportAttributesParent
  elements: List<ImportAttribute>
  multiLine: Option<Bool>
}

type NamespaceImport {
  parent: ImportClause
  name: Identifier
}

type NamespaceExport {
  parent: ExportDeclaration
  name: ModuleExportName
}

type NamespaceExportDeclaration {
  name: Identifier
}

type ExportDeclaration {
  parent: ExportDeclarationParent
  modifiers: Option<List<ModifierLike>>
  isTypeOnly: Bool
  exportClause: Option<NamedExportBindings>
  moduleSpecifier: Option<Expression>
  assertClause: Option<ImportAttributes>
  attributes: Option<ImportAttributes>
  name: Option<ExportDeclarationName>
}

type NamedImports {
  parent: ImportClause
  elements: List<ImportSpecifier>
}

type NamedExports {
  parent: ExportDeclaration
  elements: List<ExportSpecifier>
}

type ImportSpecifier {
  parent: NamedImports
  propertyName: Option<ModuleExportName>
  name: Identifier
  isTypeOnly: Bool
}

type ExportSpecifier {
  parent: NamedExports
  isTypeOnly: Bool
  propertyName: Option<ModuleExportName>
  name: ModuleExportName
}

type ExportAssignment {
  parent: SourceFile
  modifiers: Option<List<ModifierLike>>
  isExportEquals: Option<Bool>
  expression: Expression
  name: Option<ExportAssignmentName>
}

type JSDocTypeExpression {
  type_: TypeNode
}

type JSDocNameReference {
  name: JSDocNameReferenceName
}

type JSDocMemberName {
  left: JSDocMemberNameLeft
  right: Identifier
}

type JSDocAllType {
}

type JSDocUnknownType {
}

type JSDocNonNullableType {
  type_: TypeNode
  postfix: Bool
}

type JSDocNullableType {
  type_: TypeNode
  postfix: Bool
}

type JSDocOptionalType {
  type_: TypeNode
}

type JSDocFunctionType {
  name: Option<PropertyName>
  typeParameters: Option<List<TypeParameterDeclaration>>
  parameters: List<ParameterDeclaration>
  type_: Option<TypeNode>
}

type JSDocVariadicType {
  type_: TypeNode
}

type JSDocNamepathType {
  type_: TypeNode
}

type JSDoc {
  parent: HasJSDoc
  tags: Option<List<JSDocTag>>
  comment: Option<JSDocComment>
}

type JSDocLink {
  name: Option<JSDocLinkName>
  text: String
}

type JSDocLinkCode {
  name: Option<JSDocLinkCodeName>
  text: String
}

type JSDocLinkPlain {
  name: Option<JSDocLinkPlainName>
  text: String
}

type JSDocText {
  text: String
}

type JSDocUnknownTag {
  parent: JSDocUnknownTagParent
  tagName: Identifier
  comment: Option<JSDocUnknownTagComment>
}

type JSDocAugmentsTag {
  class: ExpressionWithTypeArguments
  parent: JSDocAugmentsTagParent
  tagName: Identifier
  comment: Option<JSDocAugmentsTagComment>
}

type JSDocImplementsTag {
  class: ExpressionWithTypeArguments
  parent: JSDocImplementsTagParent
  tagName: Identifier
  comment: Option<JSDocImplementsTagComment>
}

type JSDocAuthorTag {
  parent: JSDocAuthorTagParent
  tagName: Identifier
  comment: Option<JSDocAuthorTagComment>
}

type JSDocDeprecatedTag {
  parent: JSDocDeprecatedTagParent
  tagName: Identifier
  comment: Option<JSDocDeprecatedTagComment>
}

type JSDocClassTag {
  parent: JSDocClassTagParent
  tagName: Identifier
  comment: Option<JSDocClassTagComment>
}

type JSDocPublicTag {
  parent: JSDocPublicTagParent
  tagName: Identifier
  comment: Option<JSDocPublicTagComment>
}

type JSDocPrivateTag {
  parent: JSDocPrivateTagParent
  tagName: Identifier
  comment: Option<JSDocPrivateTagComment>
}

type JSDocProtectedTag {
  parent: JSDocProtectedTagParent
  tagName: Identifier
  comment: Option<JSDocProtectedTagComment>
}

type JSDocReadonlyTag {
  parent: JSDocReadonlyTagParent
  tagName: Identifier
  comment: Option<JSDocReadonlyTagComment>
}

type JSDocOverrideTag {
  parent: JSDocOverrideTagParent
  tagName: Identifier
  comment: Option<JSDocOverrideTagComment>
}

type JSDocEnumTag {
  parent: JSDoc
  typeExpression: JSDocTypeExpression
  tagName: Identifier
  comment: Option<JSDocEnumTagComment>
}

type JSDocThisTag {
  typeExpression: JSDocTypeExpression
  parent: JSDocThisTagParent
  tagName: Identifier
  comment: Option<JSDocThisTagComment>
}

type JSDocTemplateTag {
  constraint: Option<JSDocTypeExpression>
  typeParameters: List<TypeParameterDeclaration>
  parent: JSDocTemplateTagParent
  tagName: Identifier
  comment: Option<JSDocTemplateTagComment>
}

type JSDocSeeTag {
  name: Option<JSDocNameReference>
  parent: JSDocSeeTagParent
  tagName: Identifier
  comment: Option<JSDocSeeTagComment>
}

type JSDocReturnTag {
  typeExpression: Option<JSDocTypeExpression>
  parent: JSDocReturnTagParent
  tagName: Identifier
  comment: Option<JSDocReturnTagComment>
}

type JSDocTypeTag {
  typeExpression: JSDocTypeExpression
  parent: JSDocTypeTagParent
  tagName: Identifier
  comment: Option<JSDocTypeTagComment>
}

type JSDocTypedefTag {
  parent: JSDoc
  fullName: Option<JSDocTypedefTagFullName>
  name: Option<Identifier>
  typeExpression: Option<JSDocTypedefTagTypeExpression>
  tagName: Identifier
  comment: Option<JSDocTypedefTagComment>
}

type JSDocCallbackTag {
  parent: JSDoc
  fullName: Option<JSDocCallbackTagFullName>
  name: Option<Identifier>
  typeExpression: JSDocSignature
  tagName: Identifier
  comment: Option<JSDocCallbackTagComment>
}

type JSDocOverloadTag {
  parent: JSDoc
  typeExpression: JSDocSignature
  tagName: Identifier
  comment: Option<JSDocOverloadTagComment>
}

type JSDocThrowsTag {
  typeExpression: Option<JSDocTypeExpression>
  parent: JSDocThrowsTagParent
  tagName: Identifier
  comment: Option<JSDocThrowsTagComment>
}

type JSDocSignature {
  typeParameters: Option<List<JSDocTemplateTag>>
  parameters: List<JSDocParameterTag>
  type_: Option<JSDocReturnTag>
}

type JSDocPropertyTag {
  parent: JSDoc
  name: EntityName
  typeExpression: Option<JSDocTypeExpression>
  isNameFirst: Bool
  isBracketed: Bool
  tagName: Identifier
  comment: Option<JSDocPropertyTagComment>
}

type JSDocParameterTag {
  parent: JSDoc
  name: EntityName
  typeExpression: Option<JSDocTypeExpression>
  isNameFirst: Bool
  isBracketed: Bool
  tagName: Identifier
  comment: Option<JSDocParameterTagComment>
}

type JSDocTypeLiteral {
  jsDocPropertyTags: Option<List<JSDocPropertyLikeTag>>
  isArrayType: Bool
}

type JSDocSatisfiesTag {
  typeExpression: JSDocTypeExpression
  parent: JSDocSatisfiesTagParent
  tagName: Identifier
  comment: Option<JSDocSatisfiesTagComment>
}

type JSDocImportTag {
  parent: JSDoc
  importClause: Option<ImportClause>
  moduleSpecifier: Expression
  attributes: Option<ImportAttributes>
  tagName: Identifier
  comment: Option<JSDocImportTagComment>
}

type SourceFile {
  statements: List<Statement>
  fileName: String
  text: String
  amdDependencies: List<AmdDependency>
  moduleName: Option<String>
  referencedFiles: List<FileReference>
  typeReferenceDirectives: List<FileReference>
  libReferenceDirectives: List<FileReference>
  languageVariant: LanguageVariant
  isDeclarationFile: Bool
  hasNoDefaultLib: Bool
  languageVersion: ScriptTarget
  impliedNodeFormat: Option<ResolutionMode>
}

type Bundle {
  sourceFiles: List<SourceFile>
}

type SyntaxList {
}

union JSDocContainer {
  Identifier { _0: Identifier }
  TypeParameterDeclaration { _0: TypeParameterDeclaration }
  SignatureDeclarationBase { _0: SignatureDeclarationBase }
  VariableDeclaration { _0: VariableDeclaration }
  ParameterDeclaration { _0: ParameterDeclaration }
  PropertySignature { _0: PropertySignature }
  PropertyDeclaration { _0: PropertyDeclaration }
  PropertyAssignment { _0: PropertyAssignment }
  ShorthandPropertyAssignment { _0: ShorthandPropertyAssignment }
  SpreadAssignment { _0: SpreadAssignment }
  MethodDeclaration { _0: MethodDeclaration }
  ConstructorDeclaration { _0: ConstructorDeclaration }
  SemicolonClassElement { _0: SemicolonClassElement }
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
  ClassStaticBlockDeclaration { _0: ClassStaticBlockDeclaration }
  NamedTupleMember { _0: NamedTupleMember }
  BinaryExpression { _0: BinaryExpression }
  FunctionExpression { _0: FunctionExpression }
  ArrowFunction { _0: ArrowFunction }
  ParenthesizedExpression { _0: ParenthesizedExpression }
  ObjectLiteralExpression { _0: ObjectLiteralExpression }
  PropertyAccessExpression { _0: PropertyAccessExpression }
  ElementAccessExpression { _0: ElementAccessExpression }
  Statement { _0: Statement }
  CaseClause { _0: CaseClause }
  ClassLikeDeclarationBase { _0: ClassLikeDeclarationBase }
  InterfaceDeclaration { _0: InterfaceDeclaration }
  TypeAliasDeclaration { _0: TypeAliasDeclaration }
  EnumMember { _0: EnumMember }
  EnumDeclaration { _0: EnumDeclaration }
  ModuleDeclaration { _0: ModuleDeclaration }
  ImportEqualsDeclaration { _0: ImportEqualsDeclaration }
  NamespaceExportDeclaration { _0: NamespaceExportDeclaration }
  ExportDeclaration { _0: ExportDeclaration }
  ExportSpecifier { _0: ExportSpecifier }
  ExportAssignment { _0: ExportAssignment }
  JSDocSignature { _0: JSDocSignature }
}

union LocalsContainer {
  CallSignatureDeclaration { _0: CallSignatureDeclaration }
  ConstructSignatureDeclaration { _0: ConstructSignatureDeclaration }
  FunctionDeclaration { _0: FunctionDeclaration }
  MethodSignature { _0: MethodSignature }
  MethodDeclaration { _0: MethodDeclaration }
  ConstructorDeclaration { _0: ConstructorDeclaration }
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
  IndexSignatureDeclaration { _0: IndexSignatureDeclaration }
  ClassStaticBlockDeclaration { _0: ClassStaticBlockDeclaration }
  FunctionTypeNode { _0: FunctionTypeNode }
  ConstructorTypeNode { _0: ConstructorTypeNode }
  ConditionalTypeNode { _0: ConditionalTypeNode }
  MappedTypeNode { _0: MappedTypeNode }
  FunctionExpression { _0: FunctionExpression }
  ArrowFunction { _0: ArrowFunction }
  Block { _0: Block }
  ForStatement { _0: ForStatement }
  ForInStatement { _0: ForInStatement }
  ForOfStatement { _0: ForOfStatement }
  CaseBlock { _0: CaseBlock }
  CatchClause { _0: CatchClause }
  TypeAliasDeclaration { _0: TypeAliasDeclaration }
  ModuleDeclaration { _0: ModuleDeclaration }
  JSDocFunctionType { _0: JSDocFunctionType }
  JSDocEnumTag { _0: JSDocEnumTag }
  JSDocTypedefTag { _0: JSDocTypedefTag }
  JSDocCallbackTag { _0: JSDocCallbackTag }
  JSDocSignature { _0: JSDocSignature }
  SourceFile { _0: SourceFile }
}

union FlowContainer {
  Identifier { _0: Identifier }
  QualifiedName { _0: QualifiedName }
  BindingElement { _0: BindingElement }
  MethodDeclaration { _0: MethodDeclaration }
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
  ThisExpression { _0: ThisExpression }
  SuperExpression { _0: SuperExpression }
  FunctionExpression { _0: FunctionExpression }
  ArrowFunction { _0: ArrowFunction }
  PropertyAccessExpression { _0: PropertyAccessExpression }
  ElementAccessExpression { _0: ElementAccessExpression }
  MetaProperty { _0: MetaProperty }
  DebuggerStatement { _0: DebuggerStatement }
  VariableStatement { _0: VariableStatement }
  ExpressionStatement { _0: ExpressionStatement }
  IfStatement { _0: IfStatement }
  DoStatement { _0: DoStatement }
  WhileStatement { _0: WhileStatement }
  ForStatement { _0: ForStatement }
  ForInStatement { _0: ForInStatement }
  ForOfStatement { _0: ForOfStatement }
  BreakStatement { _0: BreakStatement }
  ContinueStatement { _0: ContinueStatement }
  ReturnStatement { _0: ReturnStatement }
  WithStatement { _0: WithStatement }
  SwitchStatement { _0: SwitchStatement }
  LabeledStatement { _0: LabeledStatement }
  ThrowStatement { _0: ThrowStatement }
  TryStatement { _0: TryStatement }
}

union Declaration {
  Identifier { _0: Identifier }
  NamedDeclaration { _0: NamedDeclaration }
  TypeLiteralNode { _0: TypeLiteralNode }
  NamedTupleMember { _0: NamedTupleMember }
  MappedTypeNode { _0: MappedTypeNode }
  StringLiteral { _0: StringLiteral }
  BinaryExpression { _0: BinaryExpression }
  NoSubstitutionTemplateLiteral { _0: NoSubstitutionTemplateLiteral }
  NumericLiteral { _0: NumericLiteral }
  ObjectLiteralExpressionBase { _0: ObjectLiteralExpressionBase }
  ElementAccessExpression { _0: ElementAccessExpression }
  CallExpression { _0: CallExpression }
  NewExpression { _0: NewExpression }
  JsxAttributes { _0: JsxAttributes }
  JsxAttribute { _0: JsxAttribute }
  JSDocEnumTag { _0: JSDocEnumTag }
  JSDocSignature { _0: JSDocSignature }
  JSDocPropertyLikeTag { _0: JSDocPropertyLikeTag }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
  SourceFile { _0: SourceFile }
}

union NamedDeclaration {
  DeclarationStatement { _0: DeclarationStatement }
  TypeParameterDeclaration { _0: TypeParameterDeclaration }
  SignatureDeclarationBase { _0: SignatureDeclarationBase }
  VariableDeclaration { _0: VariableDeclaration }
  ParameterDeclaration { _0: ParameterDeclaration }
  BindingElement { _0: BindingElement }
  ObjectLiteralElement { _0: ObjectLiteralElement }
  PropertyAccessExpression { _0: PropertyAccessExpression }
  ClassLikeDeclarationBase { _0: ClassLikeDeclarationBase }
  ClassElement { _0: ClassElement }
  TypeElement { _0: TypeElement }
  EnumMember { _0: EnumMember }
  ImportClause { _0: ImportClause }
  NamespaceImport { _0: NamespaceImport }
  NamespaceExport { _0: NamespaceExport }
  ImportSpecifier { _0: ImportSpecifier }
  ExportSpecifier { _0: ExportSpecifier }
  JSDocTypedefTag { _0: JSDocTypedefTag }
  JSDocCallbackTag { _0: JSDocCallbackTag }
}

union DeclarationStatement {
  FunctionDeclaration { _0: FunctionDeclaration }
  MissingDeclaration { _0: MissingDeclaration }
  ClassDeclaration { _0: ClassDeclaration }
  InterfaceDeclaration { _0: InterfaceDeclaration }
  TypeAliasDeclaration { _0: TypeAliasDeclaration }
  EnumDeclaration { _0: EnumDeclaration }
  ModuleDeclaration { _0: ModuleDeclaration }
  ImportEqualsDeclaration { _0: ImportEqualsDeclaration }
  NamespaceExportDeclaration { _0: NamespaceExportDeclaration }
  ExportDeclaration { _0: ExportDeclaration }
  ExportAssignment { _0: ExportAssignment }
}

union SignatureDeclarationBase {
  CallSignatureDeclaration { _0: CallSignatureDeclaration }
  ConstructSignatureDeclaration { _0: ConstructSignatureDeclaration }
  MethodSignature { _0: MethodSignature }
  IndexSignatureDeclaration { _0: IndexSignatureDeclaration }
  FunctionOrConstructorTypeNodeBase { _0: FunctionOrConstructorTypeNodeBase }
  JSDocFunctionType { _0: JSDocFunctionType }
}

union ObjectLiteralElement {
  PropertyAssignment { _0: PropertyAssignment }
  ShorthandPropertyAssignment { _0: ShorthandPropertyAssignment }
  SpreadAssignment { _0: SpreadAssignment }
  MethodDeclaration { _0: MethodDeclaration }
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
  JsxSpreadAttribute { _0: JsxSpreadAttribute }
}

union TypeNode {
  KeywordTypeNode { _0: KeywordTypeNode }
  ThisTypeNode { _0: ThisTypeNode }
  FunctionOrConstructorTypeNodeBase { _0: FunctionOrConstructorTypeNodeBase }
  NodeWithTypeArguments { _0: NodeWithTypeArguments }
  TypePredicateNode { _0: TypePredicateNode }
  TypeLiteralNode { _0: TypeLiteralNode }
  ArrayTypeNode { _0: ArrayTypeNode }
  TupleTypeNode { _0: TupleTypeNode }
  NamedTupleMember { _0: NamedTupleMember }
  OptionalTypeNode { _0: OptionalTypeNode }
  RestTypeNode { _0: RestTypeNode }
  UnionTypeNode { _0: UnionTypeNode }
  IntersectionTypeNode { _0: IntersectionTypeNode }
  ConditionalTypeNode { _0: ConditionalTypeNode }
  InferTypeNode { _0: InferTypeNode }
  ParenthesizedTypeNode { _0: ParenthesizedTypeNode }
  TypeOperatorNode { _0: TypeOperatorNode }
  IndexedAccessTypeNode { _0: IndexedAccessTypeNode }
  MappedTypeNode { _0: MappedTypeNode }
  LiteralTypeNode { _0: LiteralTypeNode }
  TemplateLiteralTypeNode { _0: TemplateLiteralTypeNode }
  TemplateLiteralTypeSpan { _0: TemplateLiteralTypeSpan }
  JSDocTypeExpression { _0: JSDocTypeExpression }
  JSDocType { _0: JSDocType }
}

union FunctionOrConstructorTypeNodeBase {
  FunctionTypeNode { _0: FunctionTypeNode }
  ConstructorTypeNode { _0: ConstructorTypeNode }
}

union NodeWithTypeArguments {
  ImportTypeNode { _0: ImportTypeNode }
  TypeReferenceNode { _0: TypeReferenceNode }
  TypeQueryNode { _0: TypeQueryNode }
  ExpressionWithTypeArguments { _0: ExpressionWithTypeArguments }
}

union Expression {
  OmittedExpression { _0: OmittedExpression }
  UnaryExpression { _0: UnaryExpression }
  YieldExpression { _0: YieldExpression }
  SyntheticExpression { _0: SyntheticExpression }
  BinaryExpression { _0: BinaryExpression }
  ConditionalExpression { _0: ConditionalExpression }
  ArrowFunction { _0: ArrowFunction }
  SpreadElement { _0: SpreadElement }
  AsExpression { _0: AsExpression }
  SatisfiesExpression { _0: SatisfiesExpression }
  JsxOpeningElement { _0: JsxOpeningElement }
  JsxOpeningFragment { _0: JsxOpeningFragment }
  JsxClosingFragment { _0: JsxClosingFragment }
  JsxExpression { _0: JsxExpression }
  CommaListExpression { _0: CommaListExpression }
}

union UnaryExpression {
  UpdateExpression { _0: UpdateExpression }
  DeleteExpression { _0: DeleteExpression }
  TypeOfExpression { _0: TypeOfExpression }
  VoidExpression { _0: VoidExpression }
  AwaitExpression { _0: AwaitExpression }
  TypeAssertion { _0: TypeAssertion }
}

union UpdateExpression {
  PrefixUnaryExpression { _0: PrefixUnaryExpression }
  PostfixUnaryExpression { _0: PostfixUnaryExpression }
  LeftHandSideExpression { _0: LeftHandSideExpression }
}

union LeftHandSideExpression {
  PartiallyEmittedExpression { _0: PartiallyEmittedExpression }
  MemberExpression { _0: MemberExpression }
  CallExpression { _0: CallExpression }
  NonNullExpression { _0: NonNullExpression }
}

union MemberExpression {
  PrimaryExpression { _0: PrimaryExpression }
  PropertyAccessExpression { _0: PropertyAccessExpression }
  ElementAccessExpression { _0: ElementAccessExpression }
  ExpressionWithTypeArguments { _0: ExpressionWithTypeArguments }
  TaggedTemplateExpression { _0: TaggedTemplateExpression }
}

union PrimaryExpression {
  Identifier { _0: Identifier }
  PrivateIdentifier { _0: PrivateIdentifier }
  NullLiteral { _0: NullLiteral }
  TrueLiteral { _0: TrueLiteral }
  FalseLiteral { _0: FalseLiteral }
  ThisExpression { _0: ThisExpression }
  SuperExpression { _0: SuperExpression }
  ImportExpression { _0: ImportExpression }
  FunctionExpression { _0: FunctionExpression }
  LiteralExpression { _0: LiteralExpression }
  TemplateExpression { _0: TemplateExpression }
  ParenthesizedExpression { _0: ParenthesizedExpression }
  ArrayLiteralExpression { _0: ArrayLiteralExpression }
  ObjectLiteralExpressionBase { _0: ObjectLiteralExpressionBase }
  NewExpression { _0: NewExpression }
  MetaProperty { _0: MetaProperty }
  JsxElement { _0: JsxElement }
  JsxAttributes { _0: JsxAttributes }
  JsxSelfClosingElement { _0: JsxSelfClosingElement }
  JsxFragment { _0: JsxFragment }
  MissingDeclaration { _0: MissingDeclaration }
  ClassExpression { _0: ClassExpression }
}

union LiteralLikeNode {
  TemplateLiteralLikeNode { _0: TemplateLiteralLikeNode }
  LiteralExpression { _0: LiteralExpression }
  JsxText { _0: JsxText }
}

union TemplateLiteralLikeNode {
  NoSubstitutionTemplateLiteral { _0: NoSubstitutionTemplateLiteral }
  TemplateHead { _0: TemplateHead }
  TemplateMiddle { _0: TemplateMiddle }
  TemplateTail { _0: TemplateTail }
}

union LiteralExpression {
  StringLiteral { _0: StringLiteral }
  RegularExpressionLiteral { _0: RegularExpressionLiteral }
  NoSubstitutionTemplateLiteral { _0: NoSubstitutionTemplateLiteral }
  NumericLiteral { _0: NumericLiteral }
  BigIntLiteral { _0: BigIntLiteral }
}

union ObjectLiteralExpressionBase {
  ObjectLiteralExpression { _0: ObjectLiteralExpression }
}

union Statement {
  DeclarationStatement { _0: DeclarationStatement }
  NotEmittedStatement { _0: NotEmittedStatement }
  EmptyStatement { _0: EmptyStatement }
  DebuggerStatement { _0: DebuggerStatement }
  Block { _0: Block }
  VariableStatement { _0: VariableStatement }
  ExpressionStatement { _0: ExpressionStatement }
  IfStatement { _0: IfStatement }
  IterationStatement { _0: IterationStatement }
  BreakStatement { _0: BreakStatement }
  ContinueStatement { _0: ContinueStatement }
  ReturnStatement { _0: ReturnStatement }
  WithStatement { _0: WithStatement }
  SwitchStatement { _0: SwitchStatement }
  LabeledStatement { _0: LabeledStatement }
  ThrowStatement { _0: ThrowStatement }
  TryStatement { _0: TryStatement }
  ModuleBlock { _0: ModuleBlock }
  ImportDeclaration { _0: ImportDeclaration }
}

union IterationStatement {
  DoStatement { _0: DoStatement }
  WhileStatement { _0: WhileStatement }
  ForStatement { _0: ForStatement }
  ForInStatement { _0: ForInStatement }
  ForOfStatement { _0: ForOfStatement }
}

union ClassLikeDeclarationBase {
  ClassDeclaration { _0: ClassDeclaration }
  ClassExpression { _0: ClassExpression }
}

union ClassElement {
  PropertyDeclaration { _0: PropertyDeclaration }
  MethodDeclaration { _0: MethodDeclaration }
  ConstructorDeclaration { _0: ConstructorDeclaration }
  SemicolonClassElement { _0: SemicolonClassElement }
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
  IndexSignatureDeclaration { _0: IndexSignatureDeclaration }
  ClassStaticBlockDeclaration { _0: ClassStaticBlockDeclaration }
}

union TypeElement {
  CallSignatureDeclaration { _0: CallSignatureDeclaration }
  ConstructSignatureDeclaration { _0: ConstructSignatureDeclaration }
  PropertySignature { _0: PropertySignature }
  MethodSignature { _0: MethodSignature }
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
  IndexSignatureDeclaration { _0: IndexSignatureDeclaration }
  NotEmittedTypeElement { _0: NotEmittedTypeElement }
}

union JSDocType {
  JSDocAllType { _0: JSDocAllType }
  JSDocUnknownType { _0: JSDocUnknownType }
  JSDocNonNullableType { _0: JSDocNonNullableType }
  JSDocNullableType { _0: JSDocNullableType }
  JSDocOptionalType { _0: JSDocOptionalType }
  JSDocFunctionType { _0: JSDocFunctionType }
  JSDocVariadicType { _0: JSDocVariadicType }
  JSDocNamepathType { _0: JSDocNamepathType }
  JSDocSignature { _0: JSDocSignature }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocTag {
  JSDocUnknownTag { _0: JSDocUnknownTag }
  JSDocAugmentsTag { _0: JSDocAugmentsTag }
  JSDocImplementsTag { _0: JSDocImplementsTag }
  JSDocAuthorTag { _0: JSDocAuthorTag }
  JSDocDeprecatedTag { _0: JSDocDeprecatedTag }
  JSDocClassTag { _0: JSDocClassTag }
  JSDocPublicTag { _0: JSDocPublicTag }
  JSDocPrivateTag { _0: JSDocPrivateTag }
  JSDocProtectedTag { _0: JSDocProtectedTag }
  JSDocReadonlyTag { _0: JSDocReadonlyTag }
  JSDocOverrideTag { _0: JSDocOverrideTag }
  JSDocEnumTag { _0: JSDocEnumTag }
  JSDocThisTag { _0: JSDocThisTag }
  JSDocTemplateTag { _0: JSDocTemplateTag }
  JSDocSeeTag { _0: JSDocSeeTag }
  JSDocReturnTag { _0: JSDocReturnTag }
  JSDocTypeTag { _0: JSDocTypeTag }
  JSDocTypedefTag { _0: JSDocTypedefTag }
  JSDocCallbackTag { _0: JSDocCallbackTag }
  JSDocOverloadTag { _0: JSDocOverloadTag }
  JSDocThrowsTag { _0: JSDocThrowsTag }
  JSDocPropertyLikeTag { _0: JSDocPropertyLikeTag }
  JSDocSatisfiesTag { _0: JSDocSatisfiesTag }
  JSDocImportTag { _0: JSDocImportTag }
}

union JSDocPropertyLikeTag {
  JSDocPropertyTag { _0: JSDocPropertyTag }
  JSDocParameterTag { _0: JSDocParameterTag }
}

# not an AST node; opaque here
alias __String = String

union EntityName {
  Identifier { _0: Identifier }
  QualifiedName { _0: QualifiedName }
}

union TypeParameterDeclarationParent {
  DeclarationWithTypeParameterChildren { _0: DeclarationWithTypeParameterChildren }
  InferTypeNode { _0: InferTypeNode }
}

union DeclarationWithTypeParameterChildren {
  SignatureDeclaration { _0: SignatureDeclaration }
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
  InterfaceDeclaration { _0: InterfaceDeclaration }
  TypeAliasDeclaration { _0: TypeAliasDeclaration }
  JSDocTemplateTag { _0: JSDocTemplateTag }
}

union SignatureDeclaration {
  CallSignatureDeclaration { _0: CallSignatureDeclaration }
  ConstructSignatureDeclaration { _0: ConstructSignatureDeclaration }
  MethodSignature { _0: MethodSignature }
  IndexSignatureDeclaration { _0: IndexSignatureDeclaration }
  FunctionTypeNode { _0: FunctionTypeNode }
  ConstructorTypeNode { _0: ConstructorTypeNode }
  JSDocFunctionType { _0: JSDocFunctionType }
  FunctionDeclaration { _0: FunctionDeclaration }
  MethodDeclaration { _0: MethodDeclaration }
  ConstructorDeclaration { _0: ConstructorDeclaration }
  AccessorDeclaration { _0: AccessorDeclaration }
  FunctionExpression { _0: FunctionExpression }
  ArrowFunction { _0: ArrowFunction }
}

union AccessorDeclaration {
  GetAccessorDeclaration { _0: GetAccessorDeclaration }
  SetAccessorDeclaration { _0: SetAccessorDeclaration }
}

union ClassLikeDeclaration {
  ClassDeclaration { _0: ClassDeclaration }
  ClassExpression { _0: ClassExpression }
}

union Modifier {
  AbstractKeyword
  AccessorKeyword
  AsyncKeyword
  ConstKeyword
  DeclareKeyword
  DefaultKeyword
  ExportKeyword
  InKeyword
  PrivateKeyword
  ProtectedKeyword
  PublicKeyword
  OutKeyword
  OverrideKeyword
  ReadonlyKeyword
  StaticKeyword
}

union PropertyName {
  Identifier { _0: Identifier }
  StringLiteral { _0: StringLiteral }
  NoSubstitutionTemplateLiteral { _0: NoSubstitutionTemplateLiteral }
  NumericLiteral { _0: NumericLiteral }
  ComputedPropertyName { _0: ComputedPropertyName }
  PrivateIdentifier { _0: PrivateIdentifier }
  BigIntLiteral { _0: BigIntLiteral }
}

union VariableDeclarationParent {
  VariableDeclarationList { _0: VariableDeclarationList }
  CatchClause { _0: CatchClause }
}

union BindingName {
  Identifier { _0: Identifier }
  BindingPattern { _0: BindingPattern }
}

union BindingPattern {
  ObjectBindingPattern { _0: ObjectBindingPattern }
  ArrayBindingPattern { _0: ArrayBindingPattern }
}

union VariableDeclarationListParent {
  VariableStatement { _0: VariableStatement }
  ForStatement { _0: ForStatement }
  ForOfStatement { _0: ForOfStatement }
  ForInStatement { _0: ForInStatement }
}

union ModifierLike {
  Modifier { _0: Modifier }
  Decorator { _0: Decorator }
}

union PropertySignatureParent {
  TypeLiteralNode { _0: TypeLiteralNode }
  InterfaceDeclaration { _0: InterfaceDeclaration }
}

union ObjectBindingPatternParent {
  VariableDeclaration { _0: VariableDeclaration }
  ParameterDeclaration { _0: ParameterDeclaration }
  BindingElement { _0: BindingElement }
}

union ArrayBindingPatternParent {
  VariableDeclaration { _0: VariableDeclaration }
  ParameterDeclaration { _0: ParameterDeclaration }
  BindingElement { _0: BindingElement }
}

union ArrayBindingElement {
  BindingElement { _0: BindingElement }
  OmittedExpression { _0: OmittedExpression }
}

union MethodSignatureParent {
  TypeLiteralNode { _0: TypeLiteralNode }
  InterfaceDeclaration { _0: InterfaceDeclaration }
}

union MethodDeclarationParent {
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
  ObjectLiteralExpression { _0: ObjectLiteralExpression }
}

union GetAccessorDeclarationParent {
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
  ObjectLiteralExpression { _0: ObjectLiteralExpression }
  TypeLiteralNode { _0: TypeLiteralNode }
  InterfaceDeclaration { _0: InterfaceDeclaration }
}

union SetAccessorDeclarationParent {
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
  ObjectLiteralExpression { _0: ObjectLiteralExpression }
  TypeLiteralNode { _0: TypeLiteralNode }
  InterfaceDeclaration { _0: InterfaceDeclaration }
}

union ObjectTypeDeclaration {
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
  InterfaceDeclaration { _0: InterfaceDeclaration }
  TypeLiteralNode { _0: TypeLiteralNode }
}

union ClassStaticBlockDeclarationParent {
  ClassDeclaration { _0: ClassDeclaration }
  ClassExpression { _0: ClassExpression }
}

union TypePredicateNodeParent {
  SignatureDeclaration { _0: SignatureDeclaration }
  JSDocTypeExpression { _0: JSDocTypeExpression }
}

union TypePredicateNodeParameterName {
  Identifier { _0: Identifier }
  ThisTypeNode { _0: ThisTypeNode }
}

union TupleTypeNodeElements {
  TypeNode { _0: TypeNode }
  NamedTupleMember { _0: NamedTupleMember }
}

union TypeOperatorNodeOperator {
  KeyOfKeyword
  UniqueKeyword
  ReadonlyKeyword
}

union MappedTypeNodeReadonlyToken {
  ReadonlyKeyword
  PlusToken
  MinusToken
}

union MappedTypeNodeQuestionToken {
  QuestionToken
  PlusToken
  MinusToken
}

union LiteralTypeNodeLiteral {
  NullLiteral { _0: NullLiteral }
  BooleanLiteral { _0: BooleanLiteral }
  LiteralExpression { _0: LiteralExpression }
  PrefixUnaryExpression { _0: PrefixUnaryExpression }
}

union BooleanLiteral {
  TrueLiteral { _0: TrueLiteral }
  FalseLiteral { _0: FalseLiteral }
}

union TemplateLiteralTypeSpanLiteral {
  TemplateMiddle { _0: TemplateMiddle }
  TemplateTail { _0: TemplateTail }
}

union PrefixUnaryOperator {
  PlusPlusToken
  MinusMinusToken
  PlusToken
  MinusToken
  TildeToken
  ExclamationToken
}

union PostfixUnaryOperator {
  PlusPlusToken
  MinusMinusToken
}

# not an AST node; opaque here
alias Type = String

union SyntheticExpressionTupleNameSource {
  ParameterDeclaration { _0: ParameterDeclaration }
  NamedTupleMember { _0: NamedTupleMember }
}

union BinaryOperator {
  QuestionQuestionToken
  AsteriskAsteriskToken
  AsteriskToken
  SlashToken
  PercentToken
  PlusToken
  MinusToken
  LessThanLessThanToken
  GreaterThanGreaterThanToken
  GreaterThanGreaterThanGreaterThanToken
  LessThanToken
  LessThanEqualsToken
  GreaterThanToken
  GreaterThanEqualsToken
  InstanceOfKeyword
  InKeyword
  EqualsEqualsToken
  EqualsEqualsEqualsToken
  ExclamationEqualsEqualsToken
  ExclamationEqualsToken
  AmpersandToken
  BarToken
  CaretToken
  AmpersandAmpersandToken
  BarBarToken
  EqualsToken
  PlusEqualsToken
  MinusEqualsToken
  AsteriskAsteriskEqualsToken
  AsteriskEqualsToken
  SlashEqualsToken
  PercentEqualsToken
  AmpersandEqualsToken
  BarEqualsToken
  CaretEqualsToken
  LessThanLessThanEqualsToken
  GreaterThanGreaterThanGreaterThanEqualsToken
  GreaterThanGreaterThanEqualsToken
  BarBarEqualsToken
  AmpersandAmpersandEqualsToken
  QuestionQuestionEqualsToken
  CommaToken
}

union ConciseBody {
  Block { _0: Block }
  Expression { _0: Expression }
}

union TemplateHeadParent {
  TemplateExpression { _0: TemplateExpression }
  TemplateLiteralTypeNode { _0: TemplateLiteralTypeNode }
}

union TemplateMiddleParent {
  TemplateSpan { _0: TemplateSpan }
  TemplateLiteralTypeSpan { _0: TemplateLiteralTypeSpan }
}

union TemplateTailParent {
  TemplateSpan { _0: TemplateSpan }
  TemplateLiteralTypeSpan { _0: TemplateLiteralTypeSpan }
}

union TemplateSpanLiteral {
  TemplateMiddle { _0: TemplateMiddle }
  TemplateTail { _0: TemplateTail }
}

union SpreadElementParent {
  ArrayLiteralExpression { _0: ArrayLiteralExpression }
  CallExpression { _0: CallExpression }
  NewExpression { _0: NewExpression }
}

union ObjectLiteralElementLike {
  PropertyAssignment { _0: PropertyAssignment }
  ShorthandPropertyAssignment { _0: ShorthandPropertyAssignment }
  SpreadAssignment { _0: SpreadAssignment }
  MethodDeclaration { _0: MethodDeclaration }
  AccessorDeclaration { _0: AccessorDeclaration }
}

union MemberName {
  Identifier { _0: Identifier }
  PrivateIdentifier { _0: PrivateIdentifier }
}

union TemplateLiteral {
  TemplateExpression { _0: TemplateExpression }
  NoSubstitutionTemplateLiteral { _0: NoSubstitutionTemplateLiteral }
}

union MetaPropertyKeywordToken {
  NewKeyword
  ImportKeyword
}

union JsxChild {
  JsxText { _0: JsxText }
  JsxExpression { _0: JsxExpression }
  JsxElement { _0: JsxElement }
  JsxSelfClosingElement { _0: JsxSelfClosingElement }
  JsxFragment { _0: JsxFragment }
}

union JsxAttributeLike {
  JsxAttribute { _0: JsxAttribute }
  JsxSpreadAttribute { _0: JsxSpreadAttribute }
}

union JsxOpeningLikeElement {
  JsxSelfClosingElement { _0: JsxSelfClosingElement }
  JsxOpeningElement { _0: JsxOpeningElement }
}

union JsxTagNameExpression {
  Identifier { _0: Identifier }
  ThisExpression { _0: ThisExpression }
  PropertyAccessExpression { _0: PropertyAccessExpression }
  JsxNamespacedName { _0: JsxNamespacedName }
}

union JsxAttributeName {
  Identifier { _0: Identifier }
  JsxNamespacedName { _0: JsxNamespacedName }
}

union JsxAttributeValue {
  StringLiteral { _0: StringLiteral }
  JsxExpression { _0: JsxExpression }
  JsxElement { _0: JsxElement }
  JsxSelfClosingElement { _0: JsxSelfClosingElement }
  JsxFragment { _0: JsxFragment }
}

union JsxExpressionParent {
  JsxElement { _0: JsxElement }
  JsxFragment { _0: JsxFragment }
  JsxAttributeLike { _0: JsxAttributeLike }
}

union JsxTextParent {
  JsxElement { _0: JsxElement }
  JsxFragment { _0: JsxFragment }
}

union ForInitializer {
  VariableDeclarationList { _0: VariableDeclarationList }
  Expression { _0: Expression }
}

union CaseOrDefaultClause {
  CaseClause { _0: CaseClause }
  DefaultClause { _0: DefaultClause }
}

union HeritageClauseParent {
  InterfaceDeclaration { _0: InterfaceDeclaration }
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
}

union HeritageClauseToken {
  ExtendsKeyword
  ImplementsKeyword
}

union ModuleDeclarationParent {
  ModuleBody { _0: ModuleBody }
  SourceFile { _0: SourceFile }
}

union ModuleBody {
  NamespaceBody { _0: NamespaceBody }
  JSDocNamespaceBody { _0: JSDocNamespaceBody }
}

union NamespaceBody {
  ModuleBlock { _0: ModuleBlock }
  ModuleDeclaration { _0: ModuleDeclaration }
}

union JSDocNamespaceBody {
  Identifier { _0: Identifier }
  ModuleDeclaration { _0: ModuleDeclaration }
}

union ModuleName {
  Identifier { _0: Identifier }
  StringLiteral { _0: StringLiteral }
}

union ModuleDeclarationBody {
  ModuleBody { _0: ModuleBody }
  ModuleDeclaration { _0: ModuleDeclaration }
}

union ImportEqualsDeclarationParent {
  SourceFile { _0: SourceFile }
  ModuleBlock { _0: ModuleBlock }
}

union ModuleReference {
  EntityName { _0: EntityName }
  ExternalModuleReference { _0: ExternalModuleReference }
}

union ImportDeclarationParent {
  SourceFile { _0: SourceFile }
  ModuleBlock { _0: ModuleBlock }
}

union ImportClauseParent {
  ImportDeclaration { _0: ImportDeclaration }
  JSDocImportTag { _0: JSDocImportTag }
}

union ImportPhaseModifierSyntaxKind {
  TypeKeyword
  DeferKeyword
}

union NamedImportBindings {
  NamespaceImport { _0: NamespaceImport }
  NamedImports { _0: NamedImports }
}

union ImportAttributeName {
  Identifier { _0: Identifier }
  StringLiteral { _0: StringLiteral }
}

union ImportAttributesToken {
  WithKeyword
  AssertKeyword
}

union ImportAttributesParent {
  ImportDeclaration { _0: ImportDeclaration }
  ExportDeclaration { _0: ExportDeclaration }
}

union ModuleExportName {
  Identifier { _0: Identifier }
  StringLiteral { _0: StringLiteral }
}

union ExportDeclarationParent {
  SourceFile { _0: SourceFile }
  ModuleBlock { _0: ModuleBlock }
}

union NamedExportBindings {
  NamespaceExport { _0: NamespaceExport }
  NamedExports { _0: NamedExports }
}

union ExportDeclarationName {
  Identifier { _0: Identifier }
  StringLiteral { _0: StringLiteral }
  NumericLiteral { _0: NumericLiteral }
}

union ExportAssignmentName {
  Identifier { _0: Identifier }
  StringLiteral { _0: StringLiteral }
  NumericLiteral { _0: NumericLiteral }
}

union JSDocNameReferenceName {
  EntityName { _0: EntityName }
  JSDocMemberName { _0: JSDocMemberName }
}

union JSDocMemberNameLeft {
  EntityName { _0: EntityName }
  JSDocMemberName { _0: JSDocMemberName }
}

union HasJSDoc {
  AccessorDeclaration { _0: AccessorDeclaration }
  ArrowFunction { _0: ArrowFunction }
  BinaryExpression { _0: BinaryExpression }
  Block { _0: Block }
  BreakStatement { _0: BreakStatement }
  CallSignatureDeclaration { _0: CallSignatureDeclaration }
  CaseClause { _0: CaseClause }
  ClassLikeDeclaration { _0: ClassLikeDeclaration }
  ClassStaticBlockDeclaration { _0: ClassStaticBlockDeclaration }
  ConstructorDeclaration { _0: ConstructorDeclaration }
  ConstructorTypeNode { _0: ConstructorTypeNode }
  ConstructSignatureDeclaration { _0: ConstructSignatureDeclaration }
  ContinueStatement { _0: ContinueStatement }
  DebuggerStatement { _0: DebuggerStatement }
  DoStatement { _0: DoStatement }
  ElementAccessExpression { _0: ElementAccessExpression }
  EmptyStatement { _0: EmptyStatement }
  EndOfFileToken { _0: EndOfFileToken }
  EnumDeclaration { _0: EnumDeclaration }
  EnumMember { _0: EnumMember }
  ExportAssignment { _0: ExportAssignment }
  ExportDeclaration { _0: ExportDeclaration }
  ExportSpecifier { _0: ExportSpecifier }
  ExpressionStatement { _0: ExpressionStatement }
  ForInStatement { _0: ForInStatement }
  ForOfStatement { _0: ForOfStatement }
  ForStatement { _0: ForStatement }
  FunctionDeclaration { _0: FunctionDeclaration }
  FunctionExpression { _0: FunctionExpression }
  FunctionTypeNode { _0: FunctionTypeNode }
  Identifier { _0: Identifier }
  IfStatement { _0: IfStatement }
  ImportDeclaration { _0: ImportDeclaration }
  ImportEqualsDeclaration { _0: ImportEqualsDeclaration }
  IndexSignatureDeclaration { _0: IndexSignatureDeclaration }
  InterfaceDeclaration { _0: InterfaceDeclaration }
  JSDocFunctionType { _0: JSDocFunctionType }
  JSDocSignature { _0: JSDocSignature }
  LabeledStatement { _0: LabeledStatement }
  MethodDeclaration { _0: MethodDeclaration }
  MethodSignature { _0: MethodSignature }
  ModuleDeclaration { _0: ModuleDeclaration }
  NamedTupleMember { _0: NamedTupleMember }
  NamespaceExportDeclaration { _0: NamespaceExportDeclaration }
  ObjectLiteralExpression { _0: ObjectLiteralExpression }
  ParameterDeclaration { _0: ParameterDeclaration }
  ParenthesizedExpression { _0: ParenthesizedExpression }
  PropertyAccessExpression { _0: PropertyAccessExpression }
  PropertyAssignment { _0: PropertyAssignment }
  PropertyDeclaration { _0: PropertyDeclaration }
  PropertySignature { _0: PropertySignature }
  ReturnStatement { _0: ReturnStatement }
  SemicolonClassElement { _0: SemicolonClassElement }
  ShorthandPropertyAssignment { _0: ShorthandPropertyAssignment }
  SpreadAssignment { _0: SpreadAssignment }
  SwitchStatement { _0: SwitchStatement }
  ThrowStatement { _0: ThrowStatement }
  TryStatement { _0: TryStatement }
  TypeAliasDeclaration { _0: TypeAliasDeclaration }
  TypeParameterDeclaration { _0: TypeParameterDeclaration }
  VariableDeclaration { _0: VariableDeclaration }
  VariableStatement { _0: VariableStatement }
  WhileStatement { _0: WhileStatement }
  WithStatement { _0: WithStatement }
}

# not an AST node; opaque here
alias EndOfFileToken = String

union JSDocComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocLinkName {
  EntityName { _0: EntityName }
  JSDocMemberName { _0: JSDocMemberName }
}

union JSDocLinkCodeName {
  EntityName { _0: EntityName }
  JSDocMemberName { _0: JSDocMemberName }
}

union JSDocLinkPlainName {
  EntityName { _0: EntityName }
  JSDocMemberName { _0: JSDocMemberName }
}

union JSDocUnknownTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocUnknownTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocAugmentsTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocAugmentsTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocImplementsTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocImplementsTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocAuthorTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocAuthorTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocDeprecatedTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocDeprecatedTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocClassTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocClassTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocPublicTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocPublicTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocPrivateTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocPrivateTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocProtectedTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocProtectedTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocReadonlyTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocReadonlyTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocOverrideTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocOverrideTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocEnumTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocThisTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocThisTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocTemplateTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocTemplateTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocSeeTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocSeeTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocReturnTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocReturnTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocTypeTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocTypeTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocTypedefTagFullName {
  ModuleDeclaration { _0: ModuleDeclaration }
  Identifier { _0: Identifier }
}

union JSDocTypedefTagTypeExpression {
  JSDocTypeExpression { _0: JSDocTypeExpression }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocTypedefTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocCallbackTagFullName {
  ModuleDeclaration { _0: ModuleDeclaration }
  Identifier { _0: Identifier }
}

union JSDocCallbackTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocOverloadTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocThrowsTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocThrowsTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocPropertyTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocParameterTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocSatisfiesTagParent {
  JSDoc { _0: JSDoc }
  JSDocTypeLiteral { _0: JSDocTypeLiteral }
}

union JSDocSatisfiesTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

union JSDocImportTagComment {
  String { _0: String }
  ListJSDocComment { _0: List<JSDocComment> }
}

# not an AST node; opaque here
alias AmdDependency = String

# not an AST node; opaque here
alias FileReference = String

# an enum of the compiler, held as its member name
alias LanguageVariant = String

# an enum of the compiler, held as its member name
alias ScriptTarget = String

# not an AST node; opaque here
alias ResolutionMode = String
