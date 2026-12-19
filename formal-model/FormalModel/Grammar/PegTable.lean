import FormalModel.Grammar.Peg

/-!
# The book's PEG, as a table

`grammarTable dialect nonterminal` is the book's production for
`nonterminal` (`docs/spec/language/grammar.md`), written as a
`PegExpression`: its alternatives in the book's order, its labels where
the book throws them, its predicates, joins and splits, and the levels
`r[syntax.nesting-limit]` counts, placed as `nestingWeight` and
`insideCount` place them on the tree (`Conditions.lean`) and entered
where the reading commits, where `ns-syntax` enters them: a nested
class behind `&([accessModifier] "class" name)`, a pattern, a type
factor and type arguments behind their opening token, a primary
wherever an expression is read, which the predicates
`statementBegins`, `headerExpressionBegins` and `elementBegins` place,
since entering a 129th level throws however the reading would go on
(decision 37). A top-level
choice numbers the production's alternatives as `Derives` numbers its
constructors; an inner choice is told apart by its children.

The dialects share every production but the compilation unit's, those
of their brackets -- the class body's, the method's, the tuple's and the
block's, NewspeakNext's in braces and brackets and labeled with its
`syntax.next.*` rules (`r[syntax.next.class-body]`,
`r[syntax.next.method]`, `r[syntax.next.tuple]`,
`r[syntax.next.block]`) --, those of the class header -- the class
declaration's, the superclass clause's message's and the mixin
applications', NewspeakNext's with `extends` and `with` and without `=`
(`r[syntax.next.class-declaration]`,
`r[syntax.next.inheritance-clause]`,
`r[syntax.next.mixin-application]`) -- and the predicates that look for
where a statement or a header's expression ends. The productions only
NewspeakNext's header reaches, `classFactory` and the superclass
clause's messages, are one in both tables; NewspeakNext's mixin
applications stand inside its `inheritanceListAndOrBody`, since a
production of their own would stand in Newspeak3's table too, its
superclass clause followed by `with`, which Newspeak3's superclass
clause's message may send. A module is derived in the
dialect its language id selects (`r[syntax.dialect]`,
`selectedDialect`), so the NewspeakNext table reads a module only where
its language id is `NewspeakNext`, and the Newspeak3 table every other
module.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical PegExpression

/-- `("|" | ";" | "/")`, a type expression's operators. -/
def typeOperator : PegExpression :=
  .choice [.token .bar, .token .semicolon, .selector "/"]

/-- `("=" | "::=")`, a slot's initializer's operator. -/
def initializerOperator : PegExpression :=
  .choice [.token .equals, .token .colonColonEquals]

/-- `!(")" | "." | end)`, `!("}" | "." | end)` in NewspeakNext: where a
class header's initializer expression can begin, before what closes the
header. The book's `[expression ...]` derives the same either way,
since no expression begins with these; the predicate places where the
reading commits to an expression, and so where its primary enters a
level (`r[syntax.nesting-limit]`), where `ns-syntax` does. -/
def headerExpressionBegins : Dialect → PegExpression
  | .newspeak3 =>
    .notFollowedBy (.choice [.token .rightParenthesis, .token .dot, .token .endOfInput])
  | .newspeakNext =>
    .notFollowedBy (.choice [.token .rightBrace, .token .dot, .token .endOfInput])

/-- `!("]" | ")" | "." | end)`, `!("}" | ")" | "." | end)` in
NewspeakNext: where a statement can begin, before what closes a method's
body or a block's, or a parenthesis, which closes no body but before
which no statement begins either, as `headerExpressionBegins` places a
header's expression. A tuple's closer is no such place: a statement is
read up to it, and refused there. -/
def statementBegins : Dialect → PegExpression
  | .newspeak3 =>
    .notFollowedBy (.choice [.token .rightBracket, .token .rightParenthesis, .token .dot,
      .token .endOfInput])
  | .newspeakNext =>
    .notFollowedBy (.choice [.token .rightBrace, .token .rightParenthesis, .token .dot,
      .token .endOfInput])

/-- `!("}" | "]" | ")" | end)`: where a tuple's element can begin, as
`headerExpressionBegins` places a header's expression. -/
def elementBegins : PegExpression :=
  .notFollowedBy (.choice [.token .rightBrace, .token .rightBracket, .token .rightParenthesis,
    .token .endOfInput])

/-- `name | number | string | symbol | stringHead | "(" | "[" | "{" |
"<"`: where an operand begins, a primary's first token, a number's sign
a `-` with the number joined to it, an interpolated string by its head
(`r[syntax.next.interpolation]`). -/
def operandBegins : PegExpression :=
  .choice [.terminal .name, .terminal .string, .token .decimalNumber, .token .radixNumber,
    .token .symbol, .token .stringHead, .token .leftParenthesis, .token .leftBracket,
    .token .leftBrace, .token .lessThan, .sequence [.selector "-", .touching (.token .decimalNumber)]]

/-- `["<-:"] (name | keyword | (binarySelector | "=" | "<" | ">" | "|")
operandBegins | "||" (~ specialToken)* !(~ specialToken) operandBegins)`:
where a message begins, by its first tokens, a binary operator only with
an operand's first token after it, a `||` with every special token
joined to it (`r[syntax.super]`). The `!(~ specialToken)` changes
nothing the PEG reads, whose repetition takes every joined special
token; it states that the repetition takes all of them, so that the
grammar, which reads a repetition as any number of its parts, reads the
predicate as the PEG does (`r[syntax.peg]`). -/
def messageBegins : PegExpression :=
  .sequence [.optional (.token .eventualSendOperator),
    .choice [.terminal .name, .token .keyword,
      .sequence [.choice [.token .binarySelector, .token .equals, .token .lessThan,
        .token .greaterThan, .token .bar], operandBegins],
      .sequence [.token .doubleBar, .star (.touching (.rule .specialToken)),
        .notFollowedBy (.touching (.rule .specialToken)), operandBegins]]]

/-- `"object" ("{" | "extends")`: where a NewspeakNext object literal
begins (`r[syntax.next.unreserved-word]`). -/
def objectLiteralBegins : PegExpression :=
  .sequence [.word "object", .choice [.token .leftBrace, .word "extends"]]

/-- `!("object" ("{" | "extends"))^syntax.gap.object-literal` before a
NewspeakNext primary's name: `object` before a `{` or `extends` begins an
object literal, which ns-next does not parse, refused where it stands
(`r[syntax.next.unreserved-word]`, `r[syntax.gap.object-literal]`). -/
def objectLiteralRefused : PegExpression :=
  .throwing (.notFollowedBy objectLiteralBegins) .gapObjectLiteral

/-- The keyword message a send to the implicit receiver is: Newspeak3's
`keywordMessage`, NewspeakNext's `implicitKeywordMessage`, whose generic
keyword is never `return`, which there begins a return
(`r[syntax.implicit-keyword-send]`, `r[syntax.next.return]`). -/
@[reducible] def implicitKeywordMessageOf : Dialect → Nonterminal
  | .newspeak3 => .keywordMessage
  | .newspeakNext => .implicitKeywordMessage

/-- A return statement: Newspeak3's `"^" expression^syntax.statements
["."]`, NewspeakNext's `"return" expression^syntax.next.return ["."]`
(`r[syntax.statements]`, `r[syntax.next.return]`). -/
def returnStatement : Dialect → PegExpression
  | .newspeak3 =>
    .sequence [.token .caret, .throwing (.rule .expression) .statements, .optional (.token .dot)]
  | .newspeakNext =>
    .sequence [.word "return", .throwing (.rule .expression) .nextReturn,
      .optional (.token .dot)]

/-- The rule a closing `>` throws where it is missing: `newspeak3`, the
rule of what it closes, in Newspeak3, and in NewspeakNext, which splits
no `>` (`r[syntax.next.closing-angle]`), the closing `>`'s own. -/
def closingAngleRule : Dialect → RefusalRule → RefusalRule
  | .newspeak3, newspeak3 => newspeak3
  | .newspeakNext, _ => .nextClosingAngle

/-- The rule a class's type parameters throw: NewspeakNext's own, whose
bound follows `satisfies` (`r[syntax.next.type-parameters]`). -/
def typeParametersRule : Dialect → RefusalRule
  | .newspeak3 => .typeParameters
  | .newspeakNext => .nextTypeParameters

/-- The rule a where clause throws: NewspeakNext's own, whose bound
follows `satisfies` (`r[syntax.next.where-clause]`). -/
def whereClauseRule : Dialect → RefusalRule
  | .newspeak3 => .whereClause
  | .newspeakNext => .nextWhereClause

/-- A bound's operator: Newspeak3's `<:`, NewspeakNext's `satisfies`
(`r[syntax.next.type-parameters]`, `r[syntax.next.where-clause]`). -/
def boundOperator : Dialect → PegExpression
  | .newspeak3 => .token .mixinOperator
  | .newspeakNext => .word "satisfies"

/-- The token a block type opens with: Newspeak3's `[`, NewspeakNext's
`{`, a block's (`r[syntax.next.type]`). -/
def blockOpens : Dialect → TokenKind
  | .newspeak3 => .leftBracket
  | .newspeakNext => .leftBrace

/-- The token a tuple type opens with: Newspeak3's `{`, NewspeakNext's
`[`, a tuple's (`r[syntax.next.type]`). -/
def tupleOpens : Dialect → TokenKind
  | .newspeak3 => .leftBrace
  | .newspeakNext => .leftBracket

/-- The book's PEG in `dialect` (`r[syntax.peg]`), production by
production. -/
-- spec: syntax.peg
-- spec: syntax.dialect
-- spec: syntax.compilation-unit
-- spec: syntax.language-id
-- spec: syntax.class-declaration
-- spec: syntax.inheritance-clause
-- spec: syntax.mixin-application
-- spec: syntax.class-body
-- spec: syntax.class-header
-- spec: syntax.instance-side
-- spec: syntax.class-side
-- spec: syntax.slot-section
-- spec: syntax.slot-definition
-- spec: syntax.lazy-slot
-- spec: syntax.method
-- spec: syntax.message-pattern
-- spec: syntax.type-annotation
-- spec: syntax.type
-- spec: syntax.type-parameters
-- spec: syntax.where-clause
-- spec: syntax.generic-keyword
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
-- spec: syntax.code-body
-- spec: syntax.statements
-- spec: syntax.expression
-- spec: syntax.implicit-keyword-send
-- spec: syntax.precedence
-- spec: syntax.binary-operator
-- spec: syntax.double-bar-selector
-- spec: syntax.cascade
-- spec: syntax.eventual-send
-- spec: syntax.primary
-- spec: syntax.super
-- spec: syntax.outer.send
-- spec: syntax.literal
-- spec: syntax.literal.number
-- spec: syntax.tuple
-- spec: syntax.block
-- spec: syntax.pattern
-- spec: syntax.nesting-limit
-- spec: syntax.gap.object-literal
-- spec: syntax.next.class-body
-- spec: syntax.next.method
-- spec: syntax.next.tuple
-- spec: syntax.next.block
-- spec: syntax.next.class-declaration
-- spec: syntax.next.inheritance-clause
-- spec: syntax.next.mixin-application
-- spec: syntax.next.unreserved-word
-- spec: syntax.next.type
-- spec: syntax.next.type-parameters
-- spec: syntax.next.where-clause
-- spec: syntax.next.closing-angle
-- spec: syntax.next.slot-section
-- spec: syntax.next.vertical-bar
-- spec: syntax.next.interpolation
-- spec: syntax.next.inheritance-clause.parenthesized
-- spec: syntax.next.object-literal
def grammarTable (dialect : Dialect) : Nonterminal → PegExpression
  | .compilationUnit =>
    let guard : PegExpression :=
      match dialect with
      | .newspeak3 => .notFollowedBy (.word "NewspeakNext")
      | .newspeakNext => .followedBy (.word "NewspeakNext")
    .sequence [guard, .optional (.rule .languageId), .optional (.rule .classCategory),
      .rule .classDeclaration]
  | .languageId =>
    .choice [
      .sequence [.choice [.token .classWord, .terminal .accessModifier],
        .followedBy (.choice [.rule .classCategory,
          .sequence [.optional (.terminal .accessModifier), .token .classWord,
            .terminal .name]])],
      .sequence [.notFollowedBy (.choice [.token .classWord, .terminal .accessModifier]),
        .terminal .name]]
  | .classCategory => .terminal .string
  | .classDeclaration =>
    match dialect with
    | .newspeak3 =>
      .labeledChoice [
        .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name,
          .optional (.rule .classTypeParameters), .rule .messagePattern, .token .equals,
          .rule .inheritanceListAndOrBody],
        .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name,
          .optional (.rule .classTypeParameters), .throwing (.token .equals) .classDeclaration,
          .throwing (.rule .inheritanceListAndOrBody) .classDeclaration]]
    | .newspeakNext =>
      .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name,
        .optional (.rule .classTypeParameters), .optional (.rule .classFactory),
        .throwing (.rule .inheritanceListAndOrBody) .nextClassDeclaration]
  | .classFactory =>
    .choice [
      .sequence [.notFollowedBy (.word "extends"), .rule .messagePattern],
      .sequence [.word "extends", .followedBy (.token .leftBrace)]]
  | .inheritanceListAndOrBody =>
    match dialect with
    | .newspeak3 =>
      .choice [
        .rule .classBody,
        .sequence [.rule .inheritanceClause,
          .throwing (.choice [.rule .classBody, .rule .mixinApplications]) .inheritanceClause]]
    | .newspeakNext =>
      .choice [
        .rule .classBody,
        .sequence [.word "extends",
          .throwing (.rule .receiverClause) .nextInheritanceClause,
          .throwing (.choice [.rule .classBody,
              .sequence [
                .plus (.sequence [.word "with",
                  .throwing (.rule .receiverClause) .nextMixinApplication]),
                .throwing (.choice [.token .dot, .rule .classBody]) .nextMixinApplication]])
            .nextInheritanceClause]]
  | .inheritanceClause =>
    .choice [
      .sequence [.rule .inheritancePrefix, .throwing (.terminal .name) .inheritanceClause,
        .optional (.rule .typeArguments), .optional (.rule .message)],
      .sequence [.notFollowedBy (.choice [.word "outer", .word "self", .word "super"]),
        .terminal .name, .optional (.rule .typeArguments), .optional (.rule .message)]]
  | .receiverClause =>
    match dialect with
    | .newspeak3 => .rule .inheritanceClause
    | .newspeakNext =>
      .choice [
        .rule .inheritanceClause,
        .sequence [.token .leftParenthesis,
          .throwing (.rule .expression) .nextInheritanceClauseParenthesized,
          .throwing (.token .rightParenthesis) .nextInheritanceClauseParenthesized,
          .throwing (.terminal .name) .nextInheritanceClauseParenthesized,
          .optional (.rule .typeArguments), .optional (.rule .message)]]
  | .inheritancePrefix =>
    .choice [
      .sequence [.word "outer", .throwing (.terminal .name) .inheritanceClause],
      .word "self",
      .word "super"]
  | .message =>
    match dialect with
    | .newspeak3 =>
      .choice [
        .sequence [.terminal .name, .optional (.rule .typeArguments),
          .notFollowedBy (.token .colon)],
        .sequence [.rule .binaryOperator, .rule .primary, .star (.rule .unaryMessage)],
        .sequence [.rule .genericKeyword, .rule .keywordArgument,
          .star (.sequence [.token .keyword, .rule .keywordArgument])],
        .sequence [.plus (.sequence [.token .keyword, .throwing (.rule .primary) .primary,
          .star (.rule .unaryMessage), .star (.rule .binaryMessage)])]]
    | .newspeakNext =>
      .choice [
        .sequence [.terminal .nameButNotWith, .optional (.rule .typeArguments),
          .notFollowedBy (.token .colon)],
        .sequence [.rule .binaryOperator, .rule .primary, .star (.rule .clauseUnaryMessage)],
        .sequence [.rule .genericKeyword, .rule .clauseKeywordArgument,
          .star (.sequence [.token .keyword, .rule .clauseKeywordArgument])],
        .sequence [.plus (.sequence [.token .keyword, .throwing (.rule .primary) .primary,
          .star (.rule .clauseUnaryMessage), .star (.rule .clauseBinaryMessage)])],
        .sequence [.word "with", .followedBy (.token .leftBrace)]]
  | .clauseUnaryMessage =>
    .choice [
      .sequence [.optional (.token .eventualSendOperator), .terminal .nameButNotWith,
        .optional (.rule .typeArguments), .notFollowedBy (.token .colon)],
      .sequence [.optional (.token .eventualSendOperator), .word "with",
        .followedBy (.token .leftBrace)]]
  | .clauseBinaryMessage =>
    .sequence [.optional (.token .eventualSendOperator), .rule .binaryOperator, .rule .primary,
      .star (.rule .clauseUnaryMessage)]
  | .clauseKeywordArgument =>
    .sequence [.throwing (.rule .primary) .primary, .star (.rule .clauseUnaryMessage),
      .star (.rule .clauseBinaryMessage)]
  | .mixinApplications =>
    .sequence [
      .plus (.sequence [.token .mixinOperator,
        .throwing (.rule .inheritanceClause) .mixinApplication]),
      .throwing (.choice [.token .dot, .rule .classBody]) .mixinApplication]
  | .classBody =>
    match dialect with
    | .newspeak3 =>
      .sequence [.token .leftParenthesis, .rule .classHeader,
        .throwing (.token .rightParenthesis) .classHeader,
        .throwing (.token .leftParenthesis) .classBody, .rule .instanceSide,
        .throwing (.token .rightParenthesis) .instanceSide,
        .optional (.sequence [.token .colon, .throwing (.token .leftParenthesis) .classSide,
          .rule .classSide, .throwing (.token .rightParenthesis) .classSide])]
    | .newspeakNext =>
      .sequence [.token .leftBrace, .rule .classHeader,
        .throwing (.token .rightBrace) .nextClassBody,
        .throwing (.token .leftBrace) .nextClassBody, .rule .instanceSide,
        .throwing (.token .rightBrace) .nextClassBody,
        .optional (.sequence [.token .colon, .throwing (.token .leftBrace) .nextClassBody,
          .rule .classSide, .throwing (.token .rightBrace) .nextClassBody])]
  | .classHeader =>
    .sequence [.optional (.rule .slotSection),
      .optional (.sequence [headerExpressionBegins dialect, .rule .expression,
        .star (.sequence [.token .dot, headerExpressionBegins dialect, .rule .expression]),
        .optional (.token .dot)])]
  | .instanceSide =>
    .star (.choice [.rule .nestedClass,
      .sequence [
        .notFollowedBy (.sequence [.optional (.terminal .accessModifier), .token .classWord,
          .terminal .name]),
        .labeledChoice [.rule .lazySlot, .rule .method]]])
  | .nestedClass =>
    .sequence [
      .followedBy (.sequence [.optional (.terminal .accessModifier), .token .classWord,
        .terminal .name]),
      .level (.rule .classDeclaration)]
  | .classSide => .star (.rule .method)
  | .slotSection =>
    match dialect with
    | .newspeak3 =>
      .labeledChoice [
        .sequence [.terminal .expectedBar, .terminal .expectedBar, .star (.rule .slotDefinition),
          .throwing (.terminal .expectedBar) .slotSection,
          .throwing (.terminal .expectedBar) .slotSection],
        .sequence [.terminal .expectedBar, .star (.rule .slotDefinition),
          .throwing (.terminal .expectedBar) .slotSection]]
    | .newspeakNext =>
      .labeledChoice [
        .sequence [.token .doubleBar, .star (.rule .slotDefinition),
          .throwing (.token .doubleBar) .nextSlotSection],
        .sequence [.terminal .expectedBar, .star (.rule .slotDefinition),
          .throwing (.terminal .expectedBar) .nextSlotSection]]
  | .slotDefinition =>
    .sequence [
      .choice [
        .sequence [.terminal .accessModifier, .throwing (.rule .slotName) .slotDefinition],
        .sequence [.notFollowedBy (.terminal .accessModifier), .rule .slotName]],
      .optional (.choice [
        .sequence [initializerOperator, .throwing (.rule .expression) .slotDefinition,
          .throwing (.token .dot) .slotDefinition],
        .token .dot])]
  | .slotName => .sequence [.terminal .name, .optional (.rule .type)]
  | .lazySlot =>
    .sequence [
      .choice [
        .sequence [.word "lazy", .optional (.terminal .accessModifier)],
        .sequence [.terminal .accessModifier, .word "lazy"]],
      .rule .slotName, .throwing initializerOperator .lazySlot,
      .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot]
  | .method =>
    match dialect with
    | .newspeak3 =>
      .sequence [.optional (.terminal .accessModifier), .rule .messagePattern, .token .equals,
        .token .leftParenthesis, .rule .codeBody, .throwing (.token .rightParenthesis) .method]
    | .newspeakNext =>
      .sequence [.optional (.terminal .accessModifier), .word "method",
        .throwing (.rule .messagePattern) .nextMethod, .throwing (.token .leftBrace) .nextMethod,
        .rule .codeBody, .throwing (.token .rightBrace) .nextMethod]
  | .messagePattern =>
    .sequence [
      .labeledChoice [.rule .keywordPattern, .rule .binaryPattern, .rule .unaryPattern],
      .optional (.rule .returnType), .optional (.rule .whereClause)]
  | .keywordPattern =>
    .choice [
      .rule .genericKeywordPattern,
      .plus (.sequence [.token .keyword, .throwing (.rule .parameter) .messagePattern])]
  | .binaryPattern => .sequence [.rule .binaryOperator, .rule .parameter]
  | .unaryPattern =>
    .sequence [.terminal .name, .optional (.rule .selectorTypeParameters),
      .notFollowedBy (.token .colon), .throwing (.notFollowedBy (.token .lessThan)) .messagePattern]
  | .parameter => .sequence [.terminal .name, .optional (.rule .type)]
  | .returnType =>
    match dialect with
    | .newspeak3 => .sequence [.token .caret, .rule .type]
    | .newspeakNext =>
      .sequence [.terminal (.selector "->"), .throwing (.rule .type) .nextReturnType]
  | .type =>
    .sequence [.token .lessThan, .throwing (.rule .typeExpr) .type,
      .throwing (.terminal .closingAngle) (closingAngleRule dialect .type)]
  | .typeExpr =>
    .sequence [.rule .typeTerm,
      .optional (.sequence [typeOperator, .throwing (.rule .typeExpr) .type])]
  | .typeTerm => .sequence [.rule .typeFactor, .star (.rule .typePrimary)]
  | .typeFactor =>
    .choice [
      .rule .typePrimary,
      .sequence [.followedBy (.token (blockOpens dialect)), .level (.rule .blockType)],
      .sequence [.followedBy (.token (tupleOpens dialect)), .level (.rule .tupleType)],
      .sequence [.followedBy (.token .leftParenthesis),
        .level (.sequence [.token .leftParenthesis, .throwing (.rule .typeExpr) .type,
          .throwing (.token .rightParenthesis) .type])]]
  | .typePrimary => .sequence [.terminal .name, .optional (.rule .typeArguments)]
  | .typeArguments =>
    .sequence [.followedBy (.token .leftBracket), .level (.sequence [.token .leftBracket, .throwing (.rule .typeExpr) .type,
      .star (.sequence [.selector ",", .throwing (.rule .typeExpr) .type]),
      .throwing (.token .rightBracket) .type])]
  | .tupleType =>
    match dialect with
    | .newspeak3 =>
      .sequence [.token .leftBrace,
        .optional (.sequence [.rule .typeExpr,
          .star (.sequence [.token .dot, .throwing (.rule .typeExpr) .type])]),
        .throwing (.token .rightBrace) .type]
    | .newspeakNext =>
      .sequence [.token .leftBracket,
        .optional (.sequence [.rule .typeExpr,
          .star (.sequence [.token .dot, .throwing (.rule .typeExpr) .type])]),
        .throwing (.token .rightBracket) .nextType]
  | .blockType =>
    match dialect with
    | .newspeak3 =>
      .sequence [.token .leftBracket,
        .choice [.rule .nonEmptyBlockArgList, .optional (.rule .blockReturnType)],
        .throwing (.token .rightBracket) .type]
    | .newspeakNext =>
      .sequence [.token .leftBrace,
        .choice [.rule .nonEmptyBlockArgList, .optional (.rule .blockReturnType)],
        .throwing (.token .rightBrace) .nextType]
  | .nonEmptyBlockArgList =>
    .sequence [.token .colon, .rule .blockArgTypes,
      .optional (.sequence [.token .bar, .rule .blockReturnType])]
  | .blockArgTypes =>
    .choice [
      .sequence [.rule .keywordTerm, .rule .blockArgTypes],
      .sequence [.rule .typeTerm, .optional (.sequence [.token .colon, .rule .blockArgTypes])]]
  | .keywordTerm =>
    .choice [
      .token .keyword,
      .sequence [.rule .typeFactor, .star (.rule .typePrimary), .token .keyword]]
  | .blockReturnType => .rule .typeExpr
  | .classTypeParameters =>
    let rule := typeParametersRule dialect
    .choice [
      .sequence [.token .lessThan, .token .leftBracket,
        .throwing (.terminal .name) rule,
        .star (.sequence [.selector ",", .throwing (.terminal .name) rule]),
        .throwing (.token .rightBracket) rule,
        .throwing (.terminal .closingAngle) (closingAngleRule dialect .typeParameters)],
      .rule .typeParameterDecl]
  | .typeParameterDecl =>
    let rule := typeParametersRule dialect
    .sequence [.token .leftBracket, .throwing (.rule .typeParameter) rule,
      .star (.sequence [.selector ",", .throwing (.rule .typeParameter) rule]),
      .throwing (.token .rightBracket) rule]
  | .typeParameter =>
    .sequence [.terminal .name,
      .optional (.sequence [boundOperator dialect, .throwing (.rule .typeExpr) .type])]
  | .selectorTypeParameters =>
    .sequence [.token .leftBracket, .throwing (.terminal .name) .type,
      .star (.sequence [.selector ",", .throwing (.terminal .name) .type]),
      .throwing (.token .rightBracket) .type]
  | .whereClause =>
    let rule := whereClauseRule dialect
    .sequence [.word "where", .token .leftBrace,
      .throwing (.rule .whereClauseEntry) rule,
      .star (.sequence [.selector ",", .throwing (.rule .whereClauseEntry) rule]),
      .throwing (.token .rightBrace) rule]
  | .whereClauseEntry =>
    .labeledChoice [
      .sequence [.terminal .name, boundOperator dialect, .rule .setterBound,
        .throwing (.rule .inferenceExpr) (whereClauseRule dialect)],
      .sequence [.terminal .name,
        .optional (.sequence [boundOperator dialect, .rule .typeExpr]), .token .colon,
        .touching (.token .colon), .rule .inferenceExpr],
      .sequence [.token .setterKeyword, .rule .inferenceExpr]]
  | .setterBound =>
    .choice [
      .rule .setterTerm,
      .sequence [.rule .typeTerm, typeOperator, .rule .setterBound]]
  | .setterTerm =>
    .choice [
      .token .setterKeyword,
      .sequence [.rule .typeFactor, .star (.rule .typePrimary), .token .setterKeyword]]
  | .inferenceExpr =>
    .choice [
      .level (.rule .messageInferenceExpr),
      .level (.rule .argInferenceExpr),
      .level (.rule .receiverTypeInferenceExpr),
      .level (.rule .returnTypeInferenceExpr)]
  | .argInferenceExpr =>
    .sequence [.word "arg", .rule .number,
      .optional (.sequence [.word "of", .token .leftParenthesis, .rule .inferenceExpr,
        .token .rightParenthesis])]
  | .receiverTypeInferenceExpr => .word "receiverType"
  | .returnTypeInferenceExpr =>
    .sequence [.word "returnType", .word "of", .token .leftParenthesis, .rule .inferenceExpr,
      .token .rightParenthesis]
  | .messageInferenceExpr =>
    .sequence [.rule .messageSelector, .word "message", .word "of", .token .leftParenthesis,
      .rule .inferenceExpr, .token .rightParenthesis]
  | .messageSelector =>
    .choice [.plus (.token .keyword), .rule .binaryOperator, .terminal .name]
  | .genericKeyword => .sequence [.terminal .name, .rule .typeArguments, .token .colon]
  | .genericKeywordMessage =>
    .sequence [.optional (.token .eventualSendOperator), .rule .genericKeyword,
      .rule .keywordArgument, .star (.sequence [.token .keyword, .rule .keywordArgument])]
  | .genericKeywordPattern =>
    .sequence [.rule .genericKeyword, .throwing (.rule .parameter) .messagePattern,
      .star (.sequence [.token .keyword, .throwing (.rule .parameter) .messagePattern])]
  | .keywordArgument =>
    .sequence [.throwing (.rule .primary) .primary, .star (.rule .unaryMessage),
      .star (.rule .binaryMessage)]
  | .codeBody => .sequence [.optional (.rule .slotSection), .rule .statements]
  | .statements =>
    .choice [
      returnStatement dialect,
      .sequence [statementBegins dialect, .rule .expression,
        .optional (.sequence [.token .dot, .rule .statements])],
      .throwing (.notFollowedBy (.token .dot)) .statements]
  | .expression =>
    .sequence [.star (.opensLevel (.token .setterKeyword)), .rule .sendExpression,
      .throwing (.notFollowedBy (.token .setterKeyword)) .expression,
      .throwing (.notFollowedBy (.token .eventualSendOperator)) .eventualSend]
  | .sendExpression =>
    .choice [
      .sequence [.rule (implicitKeywordMessageOf dialect),
        .throwing (.notFollowedBy (.token .semicolon)) .implicitKeywordSend],
      .sequence [.rule .primary,
        .choice [.rule .messages, .throwing (.notFollowedBy (.token .semicolon)) .cascade]]]
  | .messages =>
    .choice [
      .sequence [.plus (.rule .unaryMessage), .star (.rule .binaryMessage),
        .optional (.rule .keywordMessage), .optional (.rule .cascade)],
      .sequence [.plus (.rule .binaryMessage), .optional (.rule .keywordMessage),
        .optional (.rule .cascade)],
      .sequence [.rule .keywordMessage, .optional (.rule .cascade)]]
  | .unaryMessage =>
    .sequence [.optional (.token .eventualSendOperator), .terminal .name,
      .optional (.rule .typeArguments), .notFollowedBy (.token .colon)]
  | .binaryMessage =>
    .sequence [.optional (.token .eventualSendOperator), .rule .binaryOperator, .rule .primary,
      .star (.rule .unaryMessage)]
  | .keywordMessage =>
    .choice [
      .rule .genericKeywordMessage,
      .sequence [.optional (.token .eventualSendOperator),
        .plus (.sequence [.token .keyword, .throwing (.rule .primary) .primary,
          .star (.rule .unaryMessage), .star (.rule .binaryMessage)])]]
  | .implicitKeywordMessage =>
    .choice [
      .sequence [.optional (.token .eventualSendOperator), .rule .implicitGenericKeyword,
        .rule .keywordArgument, .star (.sequence [.token .keyword, .rule .keywordArgument])],
      .sequence [.optional (.token .eventualSendOperator),
        .plus (.sequence [.token .keyword, .throwing (.rule .primary) .primary,
          .star (.rule .unaryMessage), .star (.rule .binaryMessage)])]]
  | .implicitGenericKeyword =>
    .sequence [.terminal .nameButNotReservedNext, .rule .typeArguments, .token .colon]
  | .binaryOperator =>
    .choice [.token .binarySelector, .token .equals, .token .lessThan, .token .greaterThan,
      .token .bar, .rule .doubleBarSelector]
  | .doubleBarSelector =>
    .sequence [.token .doubleBar, .star (.touching (.rule .specialToken))]
  | .specialToken =>
    .choice [.terminal .selectorButNotMinus, .token .equals, .token .lessThan,
      .token .greaterThan, .token .bar, .token .doubleBar]
  | .cascade =>
    .plus (.sequence [.token .semicolon,
      .throwing (.choice [.rule .keywordMessage, .rule .binaryMessage, .rule .unaryMessage])
        .cascade])
  | .primary =>
    match dialect with
    | .newspeak3 =>
      .choice [
        .level (.sequence [.terminal .nameButNotReserved, .optional (.rule .typeArguments)]),
        .level (.sequence [.word "self", .optional (.rule .typeArguments)]),
        .level (.rule .literal),
        .level (.rule .block),
        .level (.sequence [.token .leftParenthesis, .throwing (.rule .expression) .primary,
          .throwing (.token .rightParenthesis) .primary]),
        .sequence [.level (.sequence [.word "super", .optional (.rule .typeArguments)]),
          .throwing (.followedBy messageBegins) .super],
        .rule .outerSend]
    | .newspeakNext =>
      .choice [
        .level (.sequence [objectLiteralRefused, .terminal .nameButNotReservedNext,
          .optional (.rule .typeArguments)]),
        .level (.sequence [.word "self", .optional (.rule .typeArguments)]),
        .level (.rule .literal),
        .level (.rule .block),
        .level (.sequence [.token .leftParenthesis, .throwing (.rule .expression) .primary,
          .throwing (.token .rightParenthesis) .primary]),
        .sequence [.level (.sequence [.word "super", .optional (.rule .typeArguments)]),
          .throwing (.followedBy messageBegins) .super],
        .rule .outerSend,
        .level (.rule .interpolation)]
  | .interpolation =>
    .sequence [.token .stringHead, .throwing (.rule .expression) .nextInterpolation,
      .star (.sequence [.token .stringMiddle,
        .throwing (.rule .expression) .nextInterpolation]),
      .throwing (.token .stringTail) .nextInterpolation]
  | .literal =>
    .choice [.rule .number, .terminal .string, .token .symbol, .rule .tuple, .rule .pattern,
      .sequence [.choice [.word "true", .word "false", .word "nil"],
        .optional (.rule .typeArguments)]]
  | .number =>
    .choice [.token .decimalNumber, .token .radixNumber,
      .sequence [.selector "-", .touching (.token .decimalNumber)]]
  | .outerSend =>
    .sequence [.level (.sequence [.word "outer", .optional (.rule .typeArguments)]),
      .throwing (.terminal .name) .outerSend, .optional (.rule .typeArguments)]
  | .tuple =>
    match dialect with
    | .newspeak3 =>
      .sequence [.token .leftBrace,
        .optional (.sequence [elementBegins, .rule .expression,
          .star (.sequence [.token .dot, elementBegins, .rule .expression]),
          .optional (.token .dot)]),
        .throwing (.token .rightBrace) .tuple]
    | .newspeakNext =>
      .sequence [.token .leftBracket,
        .optional (.sequence [elementBegins, .rule .expression,
          .star (.sequence [.token .dot, elementBegins, .rule .expression]),
          .optional (.token .dot)]),
        .throwing (.token .rightBracket) .nextTuple]
  | .block =>
    match dialect with
    | .newspeak3 =>
      .sequence [.token .leftBracket,
        .optional (.sequence [
          .plus (.sequence [.token .colon, .throwing (.rule .parameter) .messagePattern]),
          .throwing (.terminal .expectedBar) .block]),
        .rule .codeBody, .throwing (.token .rightBracket) .block]
    | .newspeakNext =>
      .sequence [.token .leftBrace,
        .optional (.sequence [
          .plus (.sequence [.token .colon, .throwing (.rule .parameter) .messagePattern]),
          .throwing (.terminal .expectedBar) .nextBlock]),
        .rule .codeBody, .throwing (.token .rightBrace) .nextBlock]
  | .pattern =>
    .sequence [.followedBy (.token .lessThan), .level (.sequence [.token .lessThan,
      .throwing (.choice [.word "_", .rule .patternLiteral,
        .plus (.sequence [.token .keyword, .optional (.rule .patternValue)])]) .pattern,
      .throwing (.terminal .closingAngle) (closingAngleRule dialect .pattern)])]
  | .patternLiteral =>
    .choice [.rule .number, .token .symbol, .terminal .string, .rule .tuple]
  | .patternValue =>
    .choice [.word "_", .rule .patternLiteral, .sequence [.selector "?", .terminal .name],
      .rule .pattern]
  | .objectLiteral =>
    match dialect with
    | .newspeak3 =>
      .sequence [.optional (.sequence [.terminal .name, .optional (.rule .keywordMessage)]),
        .rule .classBody]
    | .newspeakNext =>
      .sequence [.word "object",
        .optional (.sequence [.word "extends", .rule .receiverClause,
          .star (.sequence [.word "with", .rule .receiverClause])]),
        .rule .classBody]

end FormalModel.Grammar
