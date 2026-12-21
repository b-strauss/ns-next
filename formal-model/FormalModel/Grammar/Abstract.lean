import FormalModel.Grammar.Derivation

/-!
# The abstract syntax of a derivation tree

What a derivation tree means, without layout: `abstractOf` reads a
module's tree, and `abstractCodeBodyOf` a code body's, into the abstract
syntax (`Syntax.lean`), which `ns-next-analyzer dump-syntax` projects
`ns-syntax`'s AST onto, so that the differential run compares the two
parsers module by module (`docs/design/formal-model.md`, "The abstract
syntax of a derivation tree").

The reading is a fold: every node's meaning is computed from its
children's (`DerivationTree.fragment`), each a `Fragment` -- a token's
kind and spelling, or what a nonterminal means -- so that it recurses
structurally over the tree and nothing else, and its compiled form is
as deep as the tree. A node read from children no derivation of its
alternative has is `Fragment.malformed`, and every node above it too: a
tree no derivation has, an object literal's among them, which no
production reaches (`r[syntax.gap.object-literal]`), has no abstract
syntax, `none`.

A chain of messages is one send (`r[syntax.precedence]`): a primary's
messages, a cascade's and a keyword argument's are one list, and a send
to a parenthesized send continues its chain, as `Send::receiver_chain`
walks `ns-syntax`'s tree through every receiver that is a send,
parenthesized or not; the implicit receiver is an absent one.

A leaf's position and its joined bit are layout: a fragment holds a
token's kind and spelling alone, so that two trees differing only in the
whitespace and the comments between their tokens mean the same
(`abstractOf_layout_free`), and neither do parentheses around an
expression or a dot after the last statement, tuple element or header
expression change what a tree means, where the book says so.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Fragments -/

/-- What a node of a derivation tree means: a token's kind and
spelling, or the meaning of a nonterminal's node, each nonterminal's
its own constructor or a shared one. -/
inductive Fragment where
  /-- A leaf: its kind and spelling, its position and joined bit left
  out (`r[syntax.whitespace-free]`). -/
  | token (kind : TokenKind) (text : String)
  /-- A spelling a node stands for: a language id, a binary operator, a
  number. -/
  | text (text : String)
  | category (text : String)
  | module (module : Module)
  | classDeclaration (declaration : ClassDeclaration)
  /-- What follows a class declaration's `=`: its superclass clause, its
  mixin applications and its two sides. -/
  | classParts (superclass : Option InheritanceClause) (mixins : List InheritanceClause)
      (instanceSide : ClassBody) (classSide : Option ClassBody)
  | inheritanceClause (clause : InheritanceClause)
  | inheritancePrefix (inheritancePrefix : InheritancePrefix)
  | header (slots : List Slot) (expressions : List Expression)
  | members (members : List Member)
  | member (member : Member)
  | slots (slots : List Slot)
  | slot (slot : Slot)
  | slotName (name : String) (type : Option TypeExpression)
  /-- A message pattern with its return type and where clause. -/
  | patternWithTypes (pattern : MessagePattern) (returnType : Option TypeExpression)
      (whereClause : Option WhereClause)
  | pattern (pattern : MessagePattern)
  | parameter (parameter : Parameter)
  | type (type : TypeExpression)
  /-- A type expression's operands and operators, its operands one more
  than its operators. -/
  | typeList (operands : List TypeExpression) (operators : List TypeOperator)
  | typePrimary (primary : TypePrimary)
  | types (types : List TypeExpression)
  | blockArguments (parameters : List TypeExpression) (result : Option TypeExpression)
  | typeParameters (parameters : TypeParameters)
  | typeParameter (parameter : TypeParameter)
  | whereClause (clause : WhereClause)
  | whereEntry (entry : WhereEntry)
  | inference (inference : InferenceExpression)
  | selector (selector : Selector)
  | genericKeyword (name : String) (typeArguments : List TypeExpression)
  | codeBody (body : CodeBody)
  | statements (statements : List Statement)
  | expression (expression : Expression)
  | message (message : MessageSend)
  /-- A primary's messages and its cascade's. -/
  | messages (messages : List MessageSend) (cascade : Option (List MessageSend))
  | cascade (messages : List MessageSend)
  | literalPattern (pattern : Pattern)
  | patternLiteral (literal : PatternLiteral)
  | patternValue (value : PatternValue)
  /-- Children no derivation of the node's alternative has. -/
  | malformed

namespace Fragment

/-- A token's spelling, of any kind. -/
def anyText? : Fragment → Option String
  | .token _ spelling => some spelling
  | _ => none

/-- A token's spelling, of the kind `kind`. -/
def tokenText? (kind : TokenKind) : Fragment → Option String
  | .token tokenKind spelling => if tokenKind == kind then some spelling else none
  | _ => none

/-- Whether the fragment is a token of the kind `kind`. -/
def isToken (kind : TokenKind) (fragment : Fragment) : Bool :=
  (fragment.tokenText? kind).isSome

/-- A name's spelling: an identifier or one of the four words with
tokens of their own (`r[syntax.unreserved-word]`). -/
def name? : Fragment → Option String
  | .token kind spelling =>
    if kind == .identifier || kind == .classWord || kind == .publicWord ||
        kind == .protectedWord || kind == .privateWord then some spelling
    else none
  | _ => none

/-- An access modifier's token. -/
def accessModifier? : Fragment → Option AccessModifier
  | .token .publicWord _ => some .publicAccess
  | .token .protectedWord _ => some .protectedAccess
  | .token .privateWord _ => some .privateAccess
  | _ => none

/-- A type expression's operator token. -/
def typeOperator? : Fragment → Option TypeOperator
  | .token .bar _ => some .bar
  | .token .semicolon _ => some .semicolon
  | .token .binarySelector "/" => some .slash
  | _ => none

def text? : Fragment → Option String
  | .text found => some found
  | _ => none

def category? : Fragment → Option String
  | .category found => some found
  | _ => none

def classDeclaration? : Fragment → Option ClassDeclaration
  | .classDeclaration found => some found
  | _ => none

def inheritanceClause? : Fragment → Option InheritanceClause
  | .inheritanceClause found => some found
  | _ => none

def inheritancePrefix? : Fragment → Option InheritancePrefix
  | .inheritancePrefix found => some found
  | _ => none

def members? : Fragment → Option (List Member)
  | .members found => some found
  | _ => none

def member? : Fragment → Option Member
  | .member found => some found
  | _ => none

def slots? : Fragment → Option (List Slot)
  | .slots found => some found
  | _ => none

def slot? : Fragment → Option Slot
  | .slot found => some found
  | _ => none

def pattern? : Fragment → Option MessagePattern
  | .pattern found => some found
  | _ => none

def parameter? : Fragment → Option Parameter
  | .parameter found => some found
  | _ => none

def type? : Fragment → Option TypeExpression
  | .type found => some found
  | _ => none

def typePrimary? : Fragment → Option TypePrimary
  | .typePrimary found => some found
  | _ => none

def types? : Fragment → Option (List TypeExpression)
  | .types found => some found
  | _ => none

def typeParameters? : Fragment → Option TypeParameters
  | .typeParameters found => some found
  | _ => none

def typeParameter? : Fragment → Option TypeParameter
  | .typeParameter found => some found
  | _ => none

def whereClause? : Fragment → Option WhereClause
  | .whereClause found => some found
  | _ => none

def whereEntry? : Fragment → Option WhereEntry
  | .whereEntry found => some found
  | _ => none

def inference? : Fragment → Option InferenceExpression
  | .inference found => some found
  | _ => none

def codeBody? : Fragment → Option CodeBody
  | .codeBody found => some found
  | _ => none

def statements? : Fragment → Option (List Statement)
  | .statements found => some found
  | _ => none

def expression? : Fragment → Option Expression
  | .expression found => some found
  | _ => none

def message? : Fragment → Option MessageSend
  | .message found => some found
  | _ => none

def cascade? : Fragment → Option (List MessageSend)
  | .cascade found => some found
  | _ => none

def patternLiteral? : Fragment → Option PatternLiteral
  | .patternLiteral found => some found
  | _ => none

def patternValue? : Fragment → Option PatternValue
  | .patternValue found => some found
  | _ => none

end Fragment

/-! ## Reading a node's children -/

/-- A spelling without the colons that end it: a keyword's name, a
setter keyword's target. -/
def withoutTrailingColons (text : String) : String :=
  String.ofList (text.toList.reverse.dropWhile (· == ':')).reverse

/-- A type expression of its operands and operators: the operand alone
where there is no operator. -/
def combineTypes : List TypeExpression → List TypeOperator → Option TypeExpression
  | [operand], [] => some operand
  | operands, operators =>
    if operators.isEmpty then none else some (.combined operands operators)

/-- The type expression of a `typeExpr` node's fragment. -/
def Fragment.combined? : Fragment → Option TypeExpression
  | .typeList operands operators => combineTypes operands operators
  | _ => none

/-- A type term: its factor alone, or the factor and the primaries
applied to it. -/
def typeTerm (factor : TypeExpression) : List TypePrimary → TypeExpression
  | [] => factor
  | primaries => .term factor primaries

/-! ## A literal's value -/

/-- The value of a digit or an extended digit, `A` to `Z` being 10 to
35 (`r[lex.number.radix]`). -/
-- spec: lex.number.radix
def digitValue (character : Char) : Nat :=
  if character.isDigit then character.toNat - '0'.toNat
  else character.toNat - 'A'.toNat + 10

/-- `digits` read in `radix`, the most significant first. -/
-- spec: semantics.literal.integer
def digitsValue (radix : Nat) (digits : List Char) : Nat :=
  digits.foldl (fun value digit => value * radix + digitValue digit) 0

/-- `digitsValue` itself, a constant of its own, so that the compiled
`digitsValueByHalves` that replaces `digitsValue` reads a short text
with it rather than with itself. -/
def digitsValueFold (radix : Nat) (digits : List Char) : Nat :=
  digits.foldl (fun value digit => value * radix + digitValue digit) 0

/-- `digits` read in `radix` by halves, the high half's value times the
radix to the low half's length plus the low half's, a short text by the
fold: the fold multiplies the whole value at every digit, a time
quadratic in a literal's length, and a mebibyte of digits is a valid
literal the differential run reads. -/
def digitsValueByHalves (radix : Nat) (digits : List Char) : Nat :=
  if digits.length ≤ 64 then digitsValueFold radix digits
  else
    digitsValueByHalves radix (digits.take (digits.length / 2)) *
        radix ^ (digits.length - digits.length / 2) +
      digitsValueByHalves radix (digits.drop (digits.length / 2))
termination_by digits.length
decreasing_by
  all_goals simp only [List.length_take, List.length_drop]
  all_goals omega

/-- The fold started at `start` is `start` shifted past every digit plus
the fold started at zero. -/
theorem foldl_digits (radix : Nat) (digits : List Char) (start : Nat) :
    digits.foldl (fun value digit => value * radix + digitValue digit) start =
      start * radix ^ digits.length +
        digits.foldl (fun value digit => value * radix + digitValue digit) 0 := by
  induction digits generalizing start with
  | nil => simp
  | cons digit rest hypothesis =>
    simp only [List.foldl_cons, List.length_cons]
    rw [hypothesis, hypothesis (0 * radix + digitValue digit), Nat.zero_mul, Nat.zero_add,
      Nat.add_mul, Nat.pow_succ, Nat.mul_assoc start radix, Nat.mul_comm radix (radix ^ _),
      Nat.add_assoc]

/-- A text's value is its front's shifted past its back plus its
back's. -/
theorem digitsValue_append (radix : Nat) (front back : List Char) :
    digitsValue radix (front ++ back) =
      digitsValue radix front * radix ^ back.length + digitsValue radix back := by
  unfold digitsValue
  rw [List.foldl_append, foldl_digits]

/-- Reading by halves is reading: the compiled code reads every digit
text by halves. -/
@[csimp] theorem digitsValue_eq_digitsValueByHalves :
    @digitsValue = @digitsValueByHalves := by
  funext radix digits
  induction digits using (measure List.length).wf.induction with
  | h digits hypothesis =>
    unfold digitsValueByHalves
    split
    · rfl
    · rename_i long
      have takeShorter : (digits.take (digits.length / 2)).length < digits.length := by
        simp only [List.length_take]; omega
      have dropShorter : (digits.drop (digits.length / 2)).length < digits.length := by
        simp only [List.length_drop]; omega
      rw [← hypothesis _ takeShorter, ← hypothesis _ dropShorter]
      conv => lhs; rw [← List.take_append_drop (digits.length / 2) digits]
      rw [digitsValue_append, List.length_drop]

/-- A number's spelling taken apart: its sign, its radix, 10 where it
names none, the digits before and after its point and its exponent. -/
structure NumberParts where
  negative : Bool
  radix : Nat
  integerDigits : List Char
  fractionDigits : List Char
  exponent : Int

/-- `magnitude`, negated where `negative` says so. -/
def signed (negative : Bool) (magnitude : Nat) : Int :=
  if negative then -(magnitude : Int) else magnitude

/-- The parts of a number token's spelling (`r[lex.number]`,
`r[lex.number.radix]`): a decimal number's sign comes before its
digits, a radix number's after its `r`, a `-` in both places negating
twice, though the lexer writes no such number, and a radix is read in
base 10 (Bracha §5.1.1). Only an uppercase letter is an extended digit, so the
first `r` ends the radix and the first `e` begins the exponent. A
NewspeakNext number is read as Newspeak3 writes its value, without its
separators and with its base prefix as its radix
(`TokenCondition.numberInRadixForm`). -/
-- spec: lex.number
-- spec: lex.number.radix
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
def numberParts (text : String) : NumberParts :=
  let (leadingMinus, unsigned) : Bool × List Char :=
    match (TokenCondition.numberInRadixForm text).toList with
    | '-' :: rest => (true, rest)
    | characters => (false, characters)
  let (radix, afterRadix) : Nat × List Char :=
    match unsigned.span (· != 'r') with
    | (radixDigits, 'r' :: rest) => (digitsValue 10 radixDigits, rest)
    | _ => (10, unsigned)
  let (negative, mantissa) : Bool × List Char :=
    match afterRadix with
    | '-' :: rest => (!leadingMinus, rest)
    | characters => (leadingMinus, characters)
  let (integerDigits, afterInteger) :=
    mantissa.span (fun character => character != '.' && character != 'e')
  let (fractionDigits, afterFraction) : List Char × List Char :=
    match afterInteger with
    | '.' :: rest => rest.span (· != 'e')
    | other => ([], other)
  let exponent : Int :=
    match afterFraction with
    | 'e' :: '-' :: digits => -(digitsValue 10 digits : Int)
    | 'e' :: digits => digitsValue 10 digits
    | _ => 0
  ⟨negative, radix, integerDigits, fractionDigits, exponent⟩

/-- The integer a number without a fraction or an exponent denotes: its
digits read in its radix, signed (`r[semantics.literal.integer]`). -/
-- spec: semantics.literal.integer
def integerValue (text : String) : Int :=
  let parts := numberParts text
  signed parts.negative (digitsValue parts.radix parts.integerDigits)

/-- The exact value of a number with a fraction or an exponent, its sign
and `significand × radix ^ (-scale) × 10 ^ exponent`: its digits, those
of its fraction included, read in its radix, the number of its
fraction's digits and its exponent (`r[semantics.literal.radix]`). It is
kept as these parts, not reduced, so that a value beyond the binary64
range is told without raising ten to its exponent; the sign stands
apart so that `-0.0` keeps it. -/
-- spec: semantics.literal.radix
structure ExactNumber where
  negative : Bool
  significand : Nat
  radix : Nat
  scale : Nat
  exponent : Int

/-- The exact value of a number with a fraction or an exponent
(`r[semantics.literal.radix]`). -/
-- spec: semantics.literal.radix
def exactValue (text : String) : ExactNumber :=
  let parts := numberParts text
  ⟨parts.negative, digitsValue parts.radix (parts.integerDigits ++ parts.fractionDigits),
    parts.radix, parts.fractionDigits.length, parts.exponent⟩

/-- A positive number's bit count: `n` for `2^(n-1)` up to `2^n - 1`. -/
def bitLength (value : Nat) : Int :=
  if value = 0 then 0 else (value.log2 + 1 : Nat)

/-- The binary64 infinity's bits, its sign bit clear. -/
def infinityBits : Nat := 2047 * 2 ^ 52

/-- The binary64 sign bit. -/
def signBit : Nat := 2 ^ 63

/-- `numerator / (denominator × 2^shift)` truncated, its remainder and
the divisor it was taken against. -/
def scaledDivision (numerator denominator : Nat) (shift : Int) : Nat × Nat × Nat :=
  let (dividend, divisor) :=
    if 0 ≤ shift then (numerator, denominator * 2 ^ shift.toNat)
    else (numerator * 2 ^ (-shift).toNat, denominator)
  (dividend / divisor, dividend % divisor, divisor)

/-- The first guess at the shift that scales `numerator / denominator` to
a significand of 53 bits: the value lies in `(2^(n-d-1), 2^(n-d+1))`
for operands of `n` and `d` bits, so scaled by `2^-first` its
truncation has 53 or 54 bits. -/
def firstShift (numerator denominator : Nat) : Int :=
  bitLength numerator - bitLength denominator - 53

/-- The shift at which the truncated quotient has exactly 53 bits: the
first guess, or one more where that one left 54. -/
def secondShift (numerator denominator : Nat) : Int :=
  if (scaledDivision numerator denominator (firstShift numerator denominator)).1 ≥ 2 ^ 53 then
    firstShift numerator denominator + 1
  else firstShift numerator denominator

/-- The shift `roundQuotient` rounds at: 53 bits of significand, but
never past the subnormal range's last bit, 2^-1074. -/
def roundingShift (numerator denominator : Nat) : Int :=
  if secondShift numerator denominator < -1074 then -1074 else secondShift numerator denominator

/-- The bits of `significand × 2^exponent`, a significand below 2^53:
below 2^52 a subnormal, whose exponent is the subnormal range's; an
exponent field of 2047 or more the infinity
(`r[semantics.literal.float.range]`). -/
def encodeBinary64 (significand : Nat) (exponent : Int) : Nat :=
  if significand < 2 ^ 52 then significand
  else if 2047 ≤ exponent + 1075 then infinityBits
  else (exponent + 1075).toNat * 2 ^ 52 + (significand - 2 ^ 52)

/-- The bits of the binary64 number nearest `numerator / denominator`,
both positive (`r[semantics.literal.float]`): the quotient scaled to a
significand of 53 bits, or to the subnormal range's last bit, 2^-1074,
below it, truncated, then rounded up where twice the remainder exceeds
the divisor or equals it and the significand is odd, a tie to even
(`r[semantics.literal.float.tie]`); a significand carried to 2^53
renormalized, an exponent field of 2047 or more the infinity
(`r[semantics.literal.float.range]`). `NearestBinary64.lean` proves the
answer nearest (`roundQuotient_isNearest`). -/
-- spec: semantics.literal.float
-- spec: semantics.literal.float.tie
-- spec: semantics.literal.float.range
def roundQuotient (numerator denominator : Nat) : Nat :=
  let shift := roundingShift numerator denominator
  let division := scaledDivision numerator denominator shift
  let rounded :=
    if 2 * division.2.1 > division.2.2 ∨ (2 * division.2.1 = division.2.2 ∧ division.1 % 2 = 1) then
      division.1 + 1
    else division.1
  if rounded = 2 ^ 53 then encodeBinary64 (2 ^ 52) (shift + 1) else encodeBinary64 rounded shift

/-- The numerator of an exact number's magnitude over `denominator`:
its significand, times ten to its exponent where that is not negative. -/
def ExactNumber.numerator (value : ExactNumber) : Nat :=
  if 0 ≤ value.exponent then value.significand * 10 ^ value.exponent.toNat
  else value.significand

/-- The denominator of an exact number's magnitude: its radix to its
scale, times ten to its exponent's magnitude where that is negative. -/
def ExactNumber.denominator (value : ExactNumber) : Nat :=
  if 0 ≤ value.exponent then value.radix ^ value.scale
  else value.radix ^ value.scale * 10 ^ (-value.exponent).toNat

/-- The bits of the binary64 number nearest `value`'s magnitude
(`r[semantics.literal.float]`, `r[semantics.literal.float.range]`). With
`2^(b-1) ≤ significand < 2^b`, `2^(c-1) ≤ radix^scale < 2^c` and
`10^e ≥ 2^(3e)`, the value is above `2^(b-1-c+3e)` and below
`2^(b-c+1-3|e|)`, which tells a value at or past 2^1024, an infinity,
and one below 2^-1075, half the smallest subnormal and so a zero,
without raising ten to its exponent. `NearestBinary64.lean` proves the
answer nearest (`nearestMagnitude_isNearest`). -/
-- spec: semantics.literal.float
-- spec: semantics.literal.float.range
def nearestMagnitude (value : ExactNumber) : Nat :=
  if value.significand = 0 then 0
  else
    let radixPower := value.radix ^ value.scale
    let significandBits := bitLength value.significand
    let radixPowerBits := bitLength radixPower
    if 0 ≤ value.exponent ∧ significandBits - 1 - radixPowerBits + 3 * value.exponent ≥ 1024 then
      infinityBits
    else if value.exponent < 0 ∧
        significandBits - radixPowerBits + 1 + 3 * value.exponent ≤ -1075 then 0
    else roundQuotient value.numerator value.denominator

/-- The bits of the binary64 number nearest `value`, with its sign
(`r[semantics.literal.float]`): the magnitude's, the sign bit set for a
negative value, `-0.0` included. -/
-- spec: semantics.literal.float
def nearestBinary64 (value : ExactNumber) : Nat :=
  if value.negative then nearestMagnitude value + signBit else nearestMagnitude value

/-- The bits of the binary64 number a number with a fraction or an
exponent denotes: its exact value rounded once (`r[semantics.literal.float]`). -/
-- spec: semantics.literal.float
-- spec: semantics.literal.radix
def floatValue (text : String) : Nat :=
  nearestBinary64 (exactValue text)

/-- A single-quoted string's characters with each doubled quote read as
one (`r[lex.string.single-quoted]`). -/
-- spec: lex.string.single-quoted
def undoubled : List Char → List Char
  | '\'' :: '\'' :: rest => '\'' :: undoubled rest
  | character :: rest => character :: undoubled rest
  | [] => []

/-- Where a NewspeakNext string's characters are read: in plain text,
after a `\`, after `\u`, or among a `\u{…}` escape's digits, the
value they make so far. -/
inductive EscapeState where
  | plain
  | escaping
  | opening
  | scalar (value : Nat)

/-- The value of a hexadecimal digit, either case. -/
def hexadecimalValue? (character : Char) : Option Nat :=
  if '0' ≤ character && character ≤ '9' then some (character.toNat - '0'.toNat)
  else if 'a' ≤ character && character ≤ 'f' then some (character.toNat - 'a'.toNat + 10)
  else if 'A' ≤ character && character ≤ 'F' then some (character.toNat - 'A'.toNat + 10)
  else none

/-- One character of a NewspeakNext string read, the characters read so
far kept in reverse. It reads the strings the lexer accepted, which
hold only the escapes the escape's production takes, and no other; on
another spelling it drops an unknown escape's `\` where `ns-syntax`
keeps it, which nothing observes, since both read accepted strings
only. -/
def unescapeStep : EscapeState × List Char → Char → EscapeState × List Char
  | (.plain, read), '\\' => (.escaping, read)
  | (.plain, read), character => (.plain, character :: read)
  | (.escaping, read), 'n' => (.plain, '\n' :: read)
  | (.escaping, read), 't' => (.plain, '\t' :: read)
  | (.escaping, read), 'r' => (.plain, '\r' :: read)
  | (.escaping, read), '0' => (.plain, Char.ofNat 0 :: read)
  | (.escaping, read), 'u' => (.opening, read)
  | (.escaping, read), character => (.plain, character :: read)
  | (.opening, read), '{' => (.scalar 0, read)
  | (.opening, read), character => (.plain, character :: read)
  | (.scalar value, read), '}' => (.plain, Char.ofNat value :: read)
  | (.scalar value, read), character =>
    match hexadecimalValue? character with
    | some digit => (.scalar (value * 16 + digit), read)
    | none => (.plain, character :: read)

/-- A NewspeakNext string's characters between its quotes with each
escape read as the character it names (`r[lex.next.string.escape]`):
`\n`, `\t`, `\r`, `\0`, `\\`, `\'`, `\"` and `\u{…}`. -/
-- spec: lex.next.string.escape
def unescaped (characters : List Char) : List Char :=
  (characters.foldl unescapeStep (.plain, [])).2.reverse

/-- A text's lines, split at each line break -- a carriage return and a
line feed together one -- with `current` the characters of the line
being read, in reverse. -/
def splitLines (current : List Char) : List Char → List (List Char)
  | [] => [current.reverse]
  | '\r' :: '\n' :: rest => current.reverse :: splitLines [] rest
  | character :: rest =>
    if isLineBreak character then current.reverse :: splitLines [] rest
    else splitLines (character :: current) rest

/-- A multi-line string's line without the closing line's `indentation`,
a blank line the indentation does not begin read as empty
(`r[lex.next.string.indentation]`). -/
def unindented (indentation line : List Char) : List Char :=
  if indentation.isPrefixOf line then line.drop indentation.length
  else if line.all isIndentation then []
  else line

/-- A multi-line string's line read, its escapes taken: escaping at its
end where a `\` that begins no escape ends it but for spaces and tabs,
the continuation that joins it to the next line
(`r[lex.next.string.continuation]`), which `unescapeStep` leaves
escaping, its spaces and tabs not the string's. -/
def lineRead (line : List Char) : EscapeState × List Char :=
  match ((line.reverse.dropWhile isIndentation).reverse).foldl unescapeStep (.plain, []) with
  | (.escaping, read) => (.escaping, read)
  | _ => line.foldl unescapeStep (.plain, [])

/-- A multi-line string's line read, a raw one's, `raw`, as it stands,
with no escape and no continuation (`r[lex.next.string.raw.multi-line]`). -/
def lineReadIn (raw : Bool) (line : List Char) : EscapeState × List Char :=
  if raw then (.plain, line.reverse) else lineRead line

/-- A multi-line string's lines read: each line's escapes, but in a raw
one, `raw`, and a line feed between two lines but after a line a
continuation joins to the next (`r[lex.next.string.line-ending]`,
`r[lex.next.string.continuation]`). -/
def linesValue (raw : Bool) (indentation : List Char) : List (List Char) → List Char
  | [] => []
  | [line] => (lineReadIn raw (unindented indentation line)).2.reverse
  | line :: next :: others =>
    match lineReadIn raw (unindented indentation line) with
    | (.escaping, read) => read.reverse ++ linesValue raw indentation (next :: others)
    | (_, read) => read.reverse ++ '\n' :: linesValue raw indentation (next :: others)

/-- A NewspeakNext multi-line string's value, over its characters after
its opening `"""` (`r[lex.next.string.multi-line]`): past its line
break, the lines before its closing line -- the line `closing`, its
closing delimiter, ends --, each without the closing line's indentation
and its escapes read, but in a raw one, `raw`, joined by a line feed. On
a spelling the lexer refused it reads as far as it goes, as `ns-syntax`
does for the editor's recovered module. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
-- spec: lex.next.string.continuation
-- spec: lex.next.string.raw.multi-line
def multiLineValue (closing : List Char) (raw : Bool) (afterOpening : List Char) :
    List Char :=
  let content := match afterOpening with
    | '\r' :: '\n' :: rest => rest
    | character :: rest => if isLineBreak character then rest else afterOpening
    | [] => []
  let (lines, indentation) :=
    if closing.reverse.isPrefixOf content.reverse then
      let beforeClosing := (content.reverse.drop closing.length)
      let closingLine := beforeClosing.takeWhile (fun character => !isLineBreak character)
      if closingLine.all isIndentation then
        match beforeClosing.dropWhile (fun character => !isLineBreak character) with
        | '\n' :: '\r' :: earlier => (earlier.reverse, closingLine.reverse)
        | _ :: earlier => (earlier.reverse, closingLine.reverse)
        | [] => ([], closingLine.reverse)
      else (content, [])
    else (content, [])
  linesValue raw indentation (splitLines [] lines)

/-- A NewspeakNext raw string's value, over its characters past its `r`
(`r[lex.next.string.raw]`): what stands between its opening quote and
its closing one that as many `#` follow as its opening has, every `\`
its own; a multi-line raw string's lines read as an ordinary multi-line
string's are, without escapes (`r[lex.next.string.raw.multi-line]`). On
a spelling the lexer refused it reads as far as it goes, as `ns-syntax`
does for the editor's recovered module. -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
def rawValue (afterPrefix : List Char) : List Char :=
  let hashes := afterPrefix.takeWhile (· == '#')
  let afterHashes := afterPrefix.dropWhile (· == '#')
  if tripleQuote.isPrefixOf afterHashes then
    multiLineValue (tripleQuote ++ hashes) true (afterHashes.drop 3)
  else
    match afterHashes with
    | [] => []
    | quote :: body =>
      if (quote :: hashes).reverse.isPrefixOf body.reverse then
        (body.reverse.drop (hashes.length + 1)).reverse
      else body

/-- The text a string literal holds in `dialect`: what stands between
its quotes -- in Newspeak3 a single-quoted one's doubled quote standing
for one and a double-quoted one without any escape, in NewspeakNext
each escape read as the character it names
(`r[semantics.literal.string]`). -/
-- spec: semantics.literal.string
-- spec: lex.string.double-quoted
-- spec: lex.next.string
def stringValue (dialect : Dialect) (text : String) : String :=
  match dialect, text.toList with
  | .newspeak3, '"' :: rest => String.ofList rest.dropLast
  | .newspeak3, _ :: rest => String.ofList (undoubled rest.dropLast)
  | .newspeakNext, '"' :: '"' :: '"' :: rest =>
    String.ofList (multiLineValue tripleQuote false rest)
  | .newspeakNext, 'r' :: rest => String.ofList (rawValue rest)
  | .newspeakNext, _ :: rest => String.ofList (unescaped rest.dropLast)
  | _, [] => ""

/-- `text` without `affix` at its start, where it begins it. -/
def withoutPrefix (affix text : List Char) : List Char :=
  if affix.isPrefixOf text then text.drop affix.length else text

/-- `text` without `affix` at its end, where it ends it. -/
def withoutSuffix (affix text : List Char) : List Char :=
  (withoutPrefix affix.reverse text.reverse).reverse

/-- What opens an interpolation inside a string's text, `\(`. -/
def interpolationOpening : List Char := ['\\', '(']

/-- A multi-line interpolated string's text's lines read
(`interpolationValues`): each line without `indentation` but a first
line that continues the one an interpolation ended, `unindentFirst`
false, its escapes read, joined by a line feed or, after a continuation,
by nothing. -/
def interpolationLinesValue (indentation : List Char) :
    Bool → List (List Char) → List Char
  | _, [] => []
  | unindentFirst, [line] =>
    (lineRead (if unindentFirst then unindented indentation line else line)).2.reverse
  | unindentFirst, line :: next :: others =>
    match lineRead (if unindentFirst then unindented indentation line else line) with
    | (.escaping, read) => read.reverse ++ interpolationLinesValue indentation true (next :: others)
    | (_, read) => read.reverse ++ '\n' :: interpolationLinesValue indentation true (next :: others)

/-- The texts an interpolated string holds, over the spellings of its
head, its middles and its tail (`r[syntax.next.interpolation]`): each
without its delimiters -- the opening quote or the `)` that ends an
interpolation, and the `\(` that opens one or the closing quote -- and
read as a string's text is: a one-line string's with its escapes read,
a multi-line one's as `multiLineValue` reads its lines -- the line
break after its opening `"""` not its own, the closing line's
indentation taken from each line but the ones an interpolation's `)`
begins, each line's escapes read and the lines joined by a line feed or,
after a continuation, by nothing (`r[lex.next.string.multi-line]`,
`r[lex.next.string.indentation]`). -/
-- spec: syntax.next.interpolation
def interpolationValues (pieces : List String) : List String :=
  match pieces.map String.toList with
  | [] => []
  | head :: later =>
    let multiLine := tripleQuote.isPrefixOf head
    let quote := if multiLine then tripleQuote else head.take 1
    let count := later.length
    let segments := (head :: later).zipIdx.map fun (piece, index) =>
      let afterOpening := if index == 0 then withoutPrefix quote piece else withoutPrefix [')'] piece
      if index == count then withoutSuffix quote afterOpening
      else withoutSuffix interpolationOpening afterOpening
    if !multiLine then segments.map fun segment => String.ofList (unescaped segment)
    else
      let segments := match segments with
        | first :: others =>
          (match first with
            | '\r' :: '\n' :: rest => rest
            | character :: rest => if isLineBreak character then rest else first
            | [] => []) :: others
        | [] => []
      let closing := segments.getLastD []
      let closingLine := (closing.reverse.takeWhile fun character => !isLineBreak character).reverse
      let (indentation, segments) :=
        if closingLine.all isIndentation then
          let beforeClosingLine := (closing.reverse.drop closingLine.length)
          let lastSegment := match beforeClosingLine with
            | '\n' :: '\r' :: earlier => earlier.reverse
            | '\n' :: earlier => earlier.reverse
            | '\r' :: earlier => earlier.reverse
            | earlier => earlier.reverse
          (closingLine, segments.dropLast ++ [lastSegment])
        else ([], segments)
      segments.zipIdx.map fun (segment, index) =>
        String.ofList (interpolationLinesValue indentation (index == 0) (splitLines [] segment))

/-- An interpolated string's parts over its node's children: each text's
token its spelling and the value `values` holds for it in order, each
expression itself. -/
def interpolationParts : List String → List Fragment → List InterpolationPart
  | values, .token _ text :: rest =>
    .text text (values.headD "") :: interpolationParts values.tail rest
  | values, .expression expression :: rest =>
    .expression expression :: interpolationParts values rest
  | values, _ :: rest => interpolationParts values rest
  | _, [] => []

/-- The text of the symbol a symbol literal denotes in `dialect`: what
follows its `#`, a quoted one's text read as a string literal's
(`r[semantics.literal.symbol]`) -- in NewspeakNext of either quote
(`r[lex.next.symbol.quoted]`). -/
-- spec: semantics.literal.symbol
-- spec: lex.next.symbol.quoted
def symbolValue (dialect : Dialect) (text : String) : String :=
  match dialect, text.toList with
  | .newspeak3, '#' :: '\'' :: rest => String.ofList (undoubled rest.dropLast)
  | .newspeakNext, '#' :: '\'' :: rest => String.ofList (unescaped rest.dropLast)
  | .newspeakNext, '#' :: '"' :: rest => String.ofList (unescaped rest.dropLast)
  | _, '#' :: rest => String.ofList rest
  | _, other => String.ofList other

/-- Each escape has the value it names, either quote alike, and a
scalar value's escape its character in either case
(`crates/ns-syntax/src/literal_values.rs`'s `escapes_have_their_values`). -/
-- spec: lex.next.string.escape
theorem escapes_have_their_values :
    stringValue .newspeakNext "'\\n\\t\\r\\0\\\\\\'\\\"'" = "\n\t\r\x00\\'\"" ∧
      stringValue .newspeakNext "\"\\u{41}\\u{1f600}\\u{1F600}\"" = "A😀😀" ∧
      stringValue .newspeakNext "'it\\'s'" = "it's" := by
  decide +kernel

/-- A multi-line string's lines lose the closing line's indentation, a
blank line reads empty where the indentation does not begin it, every
line break reads as a line feed, a `\` before a line break joins two
lines, and quotes stand freely (`literal_values.rs`'s tests of the same
names). -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
-- spec: lex.next.string.continuation
theorem multi_line_strings_have_their_values :
    stringValue .newspeakNext "\"\"\"\n    a\n      b\n    \"\"\"" = "a\n  b" ∧
      stringValue .newspeakNext "\"\"\"\n\t\ta\n\t\t\tb\n\t\t\"\"\"" = "a\n\tb" ∧
      stringValue .newspeakNext "\"\"\"\na\n\"\"\"" = "a" ∧
      stringValue .newspeakNext "\"\"\"\n  \"\"\"" = "" ∧
      stringValue .newspeakNext "\"\"\"\n  a  \n  \"\"\"" = "a  " ∧
      stringValue .newspeakNext "\"\"\"\n    a\n\n  \n      \n    b\n    \"\"\"" =
        "a\n\n\n  \nb" ∧
      stringValue .newspeakNext "\"\"\"\n\n  \"\"\"" = "" ∧
      stringValue .newspeakNext "\"\"\"\n  a\n    b\n\n  c\n  \"\"\"" = "a\n  b\n\nc" ∧
      stringValue .newspeakNext "\"\"\"\r\n  a\r\n    b\r\n\r\n  c\r\n  \"\"\"" = "a\n  b\n\nc" ∧
      stringValue .newspeakNext "\"\"\"\r  a\r    b\r\r  c\r  \"\"\"" = "a\n  b\n\nc" ∧
      stringValue .newspeakNext "\"\"\"\r\na\\rb\r\n\"\"\"" = "a\rb" ∧
      stringValue .newspeakNext "\"\"\"\n  a \\\n    b\\\n  c\n  \"\"\"" = "a   bc" ∧
      stringValue .newspeakNext "\"\"\"\r\n  a \\\r\n    b\\\r\n  c\r\n  \"\"\"" = "a   bc" ∧
      stringValue .newspeakNext "\"\"\"\r  a \\\r    b\\\r  c\r  \"\"\"" = "a   bc" ∧
      stringValue .newspeakNext "\"\"\"\n  a\\ \n  b\n  \"\"\"" = "ab" ∧
      stringValue .newspeakNext "\"\"\"\r\n  a \\ \t\r\n    b\\\r\n  c\r\n  \"\"\"" = "a   bc" ∧
      stringValue .newspeakNext "\"\"\"\n  a\\\\ \n  \"\"\"" = "a\\ " ∧
      stringValue .newspeakNext "\"\"\"\n  \" \"\" \\\"\"\" \\u{41}\n  \"\"\"" = "\" \"\" \"\"\" A" := by
  decide +kernel

/-- A raw string's value is what stands between its delimiters, every
`\` its own; a multi-line raw string's lines lose the closing line's
indentation and keep everything else; a spelling the lexer refused, which
the editor's recovered module holds, is read as far as it goes
(`literal_values.rs`'s tests of the same names). -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.indentation
theorem a_raw_string_is_what_stands_between_its_delimiters :
    stringValue .newspeakNext "r'C:\\temp'" = "C:\\temp" ∧
      stringValue .newspeakNext "r\"\\(x)\\n\"" = "\\(x)\\n" ∧
      stringValue .newspeakNext "r#\"say \"hi\"\"#" = "say \"hi\"" ∧
      stringValue .newspeakNext "r##\"a\"#b\"##" = "a\"#b" ∧
      stringValue .newspeakNext "r''" = "" ∧
      stringValue .newspeakNext "r\"\"\"\r\n  a\\\r\n    \\n\r\n\r\n  b\r\n  \"\"\"" =
        "a\\\n  \\n\n\nb" ∧
      stringValue .newspeakNext "r#\"\"\"\n  a \"\"\" b\n  \"\"\"#" = "a \"\"\" b" ∧
      stringValue .newspeakNext "r'" = "" ∧
      stringValue .newspeakNext "r'ab" = "ab" ∧
      stringValue .newspeakNext "r#\"a\n" = "a\n" ∧
      stringValue .newspeakNext "r#\"\"\"" = "" ∧
      stringValue .newspeakNext "r\"\"\"\n  a" = "  a" := by
  decide +kernel

/-- An interpolated string's texts are its pieces without their
delimiters, escapes read; a multi-line one's lines that begin in a text
lose the closing line's indentation, the text after an interpolation on
its line kept as written, and every line break reads as a line feed
(`crates/ns-syntax/tests/dialects.rs`'s
`an_interpolation_is_its_texts_and_its_expressions` and
`a_multi_line_interpolation_strips_the_indentation_of_its_lines`). -/
-- spec: syntax.next.interpolation
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
theorem interpolations_have_their_values :
    interpolationValues ["\"x = \\(", ")!\""] = ["x = ", "!"] ∧
      interpolationValues ["\"\\(", ")\\(", ")\""] = ["", "", ""] ∧
      interpolationValues ["'a\\t\\(", ")\\n'"] = ["a\t", "\n"] ∧
      interpolationValues ["\"\"\"\n    a \\(", ") b\n    c \\(", ")\n    \"\"\""] =
        ["a ", " b\nc ", ""] ∧
      interpolationValues ["\"\"\"\r\n  \\(", ")\r\n    d\r\n  \"\"\""] = ["", "\n  d"] ∧
      interpolationValues ["\"\"\"\n  a \\(", ") b\n  c\n  \"\"\""] = ["a ", " b\nc"] := by
  decide +kernel

/-- A quoted symbol's value is its string's, escapes read
(`a_quoted_symbol_takes_the_escapes`), and Newspeak3's values are
unchanged (`newspeak3_values_are_unchanged`). -/
-- spec: lex.next.symbol.quoted
-- spec: semantics.literal.symbol
-- spec: semantics.literal.string
theorem a_quoted_symbol_takes_the_escapes :
    symbolValue .newspeakNext "#\"a b\"" = "a b" ∧
      symbolValue .newspeakNext "#'it\\'s\\n'" = "it's\n" ∧
      symbolValue .newspeakNext "#at:put:" = "at:put:" ∧
      symbolValue .newspeak3 "#'it''s'" = "it's" ∧
      stringValue .newspeak3 "'a\\n'" = "a\\n" ∧
      stringValue .newspeak3 "\"a\\n\"" = "a\\n" := by
  decide +kernel

/-- A number literal by its spelling: a float where it holds a fraction
or an exponent, as `ns-syntax` tells them apart (`r[syntax.literal]`),
with its value. -/
-- spec: syntax.literal
def numberLiteral (text : String) : Literal :=
  if text.toList.any (fun character => character == '.' || character == 'e') then
    .float text (floatValue text)
  else .integer text (integerValue text)

/-- A pattern's number literal by its spelling, as `numberLiteral`. -/
-- spec: syntax.pattern
def numberPatternLiteral (text : String) : PatternLiteral :=
  if text.toList.any (fun character => character == '.' || character == 'e') then
    .float text (floatValue text)
  else .integer text (integerValue text)

/-- `messages` sent to `receiver`, one after another: a send to a send
continues its chain, so that a chain is one send with its messages in a
list however it was grouped (`r[syntax.precedence]`), as
`Send::receiver_chain` walks `ns-syntax`'s tree; no message leaves the
receiver as it is. -/
-- spec: syntax.precedence
-- spec: syntax.primary
def sendChain (receiver : Expression) (messages : List MessageSend) : Expression :=
  match messages with
  | [] => receiver
  | _ :: _ =>
    match receiver with
    | .send start earlier => .send start (earlier ++ messages)
    | other => .send (some other) messages

/-- A cascade after `messages` sent to `receiver`: the receiver of the
chain's last message, the last message and the cascade's
(`r[syntax.cascade]`). -/
-- spec: syntax.cascade
def cascadeOn (receiver : Expression) (messages rest : List MessageSend) : Option Expression :=
  let (start, chain) :=
    match receiver with
    | .send start earlier => (start, earlier ++ messages)
    | other => (some other, messages)
  match chain.getLast? with
  | none => none
  | some last =>
    let before := chain.dropLast
    some (.cascade (if before.isEmpty then start else some (.send start before)) last rest)

/-- The groups of a list of fragments each keyword token begins, with
the keyword's spelling, and what stands before the first: a keyword
message's parts and a keyword pattern's. A fold, so that it recurses
structurally. -/
def keywordGroups (fragments : List Fragment) :
    List Fragment × List (String × List Fragment) :=
  fragments.foldr (fun fragment (current, groups) =>
    match fragment.tokenText? .keyword with
    | some keyword => ([], (keyword, current) :: groups)
    | none => (fragment :: current, groups)) ([], [])

/-- A keyword message's argument: a primary and the unary and binary
messages sent to it. -/
def keywordArgument (fragments : List Fragment) : Option Expression :=
  match fragments with
  | first :: rest => do
    let primary ← first.expression?
    return sendChain primary (rest.filterMap Fragment.message?)
  | [] => none

/-- Whether a message's fragments begin with `<-:` (`r[syntax.eventual-send]`). -/
def beginsEventual : List Fragment → Bool
  | first :: _ => first.isToken .eventualSendOperator
  | [] => false

/-- The fragments after a leading `<-:`. -/
def afterEventual : List Fragment → List Fragment
  | first :: rest => if first.isToken .eventualSendOperator then rest else first :: rest
  | [] => []

/-- A list's elements, each read by `read`, or none where one is not. -/
def readAll {α : Type} (read : Fragment → Option α) (fragments : List Fragment) :
    Option (List α) :=
  fragments.mapM read

/-! ## What each node means -/

/-- A module: `[languageId] [classCategory] classDeclaration`, the
dialect its language id selects (`r[syntax.compilation-unit]`,
`r[syntax.language-id]`): an unknown id, which no valid tree holds
(`r[syntax.language-id.unknown]`), Newspeak3, as the relation derives
it. -/
-- spec: syntax.compilation-unit
-- spec: syntax.language-id
def readModule (children : List Fragment) : Option Fragment := do
  let declaration ← children.findSome? Fragment.classDeclaration?
  let languageId := children.findSome? Fragment.text?
  let dialect := (dialectOfLanguageId languageId).getD .newspeak3
  return .module ⟨languageId, dialect, children.findSome? Fragment.category?, declaration⟩

/-- A class declaration, with a message pattern or, in the reading
without one, the factory none (`r[syntax.class-declaration]`). -/
-- spec: syntax.class-declaration
def readClassDeclaration (children : List Fragment) : Option Fragment := do
  let (access, afterAccess) :=
    match children with
    | first :: rest =>
      match first.accessModifier? with
      | some modifier => (some modifier, rest)
      | none => (none, first :: rest)
    | [] => (none, [])
  match afterAccess with
  | _classToken :: nameToken :: rest =>
    let name ← nameToken.name?
    let factory := rest.findSome? fun fragment =>
      match fragment with
      | .patternWithTypes pattern returnType whereClause => some (pattern, returnType, whereClause)
      | _ => none
    let parts ← rest.findSome? fun fragment =>
      match fragment with
      | .classParts superclass mixins instanceSide classSide =>
        some (superclass, mixins, instanceSide, classSide)
      | _ => none
    let (superclass, mixins, instanceSide, classSide) := parts
    return .classDeclaration ⟨access, name, rest.findSome? Fragment.typeParameters?,
      factory.map (·.1), factory.bind (·.2.1), factory.bind (·.2.2), superclass, mixins,
      instanceSide, classSide⟩
  | _ => none

/-- The class side of `members`: none where it declares nothing, since
an empty class side `: ()` and an absent one are the same program
(decision 44). -/
-- spec: syntax.class-side
-- spec: semantics.class-side
def classSideOf (members : List Member) : Option ClassBody :=
  if members.isEmpty then none else some ⟨[], [], members⟩

/-- A class body's two sides: the header's slots and expressions and the
instance side's members, and the class side's methods, an empty class
side read as none (`r[syntax.class-body]`, `classSideOf`). -/
-- spec: syntax.class-body
def readClassBody (children : List Fragment) : Option (ClassBody × Option ClassBody) := do
  let (slots, expressions) ← children.findSome? fun fragment =>
    match fragment with
    | .header slots expressions => some (slots, expressions)
    | _ => none
  match children.filterMap Fragment.members? with
  | [members] => return (⟨slots, expressions, members⟩, none)
  | [members, classMembers] => return (⟨slots, expressions, members⟩, classSideOf classMembers)
  | _ => none

/-- The two sides a `classBody` node's fragment or a mixin application's
`.` gives: an empty instance side and no class side
(`r[syntax.mixin-application]`). -/
def Fragment.sides? : Fragment → Option (ClassBody × Option ClassBody)
  | .classParts none [] instanceSide classSide => some (instanceSide, classSide)
  | .token .dot _ => some (⟨[], [], []⟩, none)
  | _ => none

/-- A slot definition or a lazy slot: its access modifier, name and
type, and how it is initialized (`r[syntax.slot-definition]`,
`r[syntax.lazy-slot]`). -/
-- spec: syntax.slot-definition
-- spec: syntax.lazy-slot
def readSlot (lazy : Bool) (children : List Fragment) : Option Fragment := do
  let (name, type) ← children.findSome? fun fragment =>
    match fragment with
    | .slotName name type => some (name, type)
    | _ => none
  let mutability :=
    if children.any (·.isToken .equals) then SlotMutability.immutable
    else if children.any (·.isToken .colonColonEquals) then .mutableInitialized
    else .mutableBare
  return .slot ⟨children.findSome? Fragment.accessModifier?, name, type, mutability,
    children.findSome? Fragment.expression?, lazy, false⟩

/-- A keyword pattern's parts: each keyword without its colon and the
parameter after it (`r[syntax.message-pattern]`). -/
-- spec: syntax.message-pattern
def keywordParts (keywords : List String) (parameters : List Parameter) :
    Option (List KeywordPart) :=
  if keywords.length == parameters.length then
    some ((keywords.zip parameters).map fun (keyword, parameter) =>
      ⟨withoutTrailingColons keyword, parameter⟩)
  else none

/-- A pattern literal's keywords, each with its optional value
(`r[syntax.pattern]`). -/
-- spec: syntax.pattern
def patternKeywords (groups : List (String × List Fragment)) : List PatternKeyword :=
  groups.map fun (keyword, values) => ⟨keyword, values.findSome? Fragment.patternValue?⟩

/-- A unary message's meaning: its selector, whether `<-:` begins it,
and its type arguments. -/
def readUnaryMessage (children : List Fragment) : Option Fragment := do
  let name ← (← (afterEventual children).head?).name?
  return .message ⟨.unary name, [], beginsEventual children,
    children.findSome? Fragment.types?⟩

/-- A binary message's meaning: its operator and its argument, the
primary with the unary messages sent to it. -/
def readBinaryMessage (children : List Fragment) : Option Fragment :=
  match afterEventual children with
  | operator :: primary :: unaries => do
    return .message ⟨.binary (← operator.text?),
      [sendChain (← primary.expression?) (unaries.filterMap Fragment.message?)],
      beginsEventual children, none⟩
  | _ => none

/-- A generic keyword message's meaning: its keywords, its arguments and
the generic keyword's type arguments. -/
def readGenericKeywordMessage (children : List Fragment) : Option Fragment :=
  let eventual := beginsEventual children
  match afterEventual children with
  | .genericKeyword name typeArguments :: rest => do
    let (first, groups) := keywordGroups rest
    let arguments ← (first :: groups.map (·.2)).mapM keywordArgument
    return .message ⟨.keyword (String.join ((name ++ ":") :: groups.map (·.1))), arguments,
      eventual, some typeArguments⟩
  | _ => none

/-- A keyword message's meaning: its keywords and their arguments. -/
def readKeywordMessage (children : List Fragment) : Option Fragment := do
  let (_, groups) := keywordGroups children
  let arguments ← groups.mapM (keywordArgument ·.2)
  return .message ⟨.keyword (String.join (groups.map (·.1))), arguments,
    beginsEventual children, none⟩

/-- What a node of `nonterminal`'s alternative `alternative` means,
from what its children mean, its strings and symbols read in `dialect`:
none where no derivation of the alternative has such children. -/
def readNode (dialect : Dialect) (nonterminal : Nonterminal) (alternative : Nat)
    (children : List Fragment) :
    Option Fragment :=
  match nonterminal, alternative with
  | .compilationUnit, _ => readModule children
  | .languageId, _ => do return .text (← (← children.head?).anyText?)
  | .classCategory, _ => do return .category (← (← children.head?).anyText?)
  | .classDeclaration, _ => readClassDeclaration children
  | .inheritanceListAndOrBody, 0 => do
    let (instanceSide, classSide) ← (← children.head?).sides?
    return .classParts none [] instanceSide classSide
  | .inheritanceListAndOrBody, _ =>
    match children with
    | [clause, rest] => do
      let superclass ← clause.inheritanceClause?
      match rest with
      | .classParts none mixins instanceSide classSide =>
        return .classParts (some superclass) mixins instanceSide classSide
      | _ => none
    | _extends :: clause :: rest => do
      let (instanceSide, classSide) ← (← rest.getLast?).sides?
      return .classParts (some (← clause.inheritanceClause?))
        (rest.filterMap Fragment.inheritanceClause?) instanceSide classSide
    | _ => none
  | .inheritanceClause, _ => do
    let inheritancePrefix := children.findSome? Fragment.inheritancePrefix?
    let receiver ← children.findSome? Fragment.name?
    return .inheritanceClause ⟨inheritancePrefix, receiver, children.findSome? Fragment.types?,
      (children.findSome? Fragment.message?).toList⟩
  | .inheritancePrefix, 0 => do
    match children with
    | [_, name] => return .inheritancePrefix (.outerPrefix (← name.name?))
    | _ => none
  | .inheritancePrefix, 1 => some (.inheritancePrefix .selfPrefix)
  | .inheritancePrefix, _ => some (.inheritancePrefix .superPrefix)
  | .message, 0 => readUnaryMessage children
  | .message, 1 => readBinaryMessage children
  | .message, 2 => readGenericKeywordMessage children
  | .message, 3 => readKeywordMessage children
  | .message, _ => readUnaryMessage children
  | .mixinApplications, _ => do
    let (instanceSide, classSide) ← (← children.getLast?).sides?
    return .classParts none (children.filterMap Fragment.inheritanceClause?) instanceSide
      classSide
  | .classBody, _ => do
    let (instanceSide, classSide) ← readClassBody children
    return .classParts none [] instanceSide classSide
  | .classHeader, _ =>
    some (.header ((children.findSome? Fragment.slots?).getD [])
      (children.filterMap Fragment.expression?))
  | .instanceSide, _ => some (.members (children.filterMap Fragment.member?))
  | .nestedClass, _ => do
    return .member (.nestedClass (← (← children.head?).classDeclaration?))
  | .classSide, _ => some (.members (children.filterMap Fragment.member?))
  | .slotSection, alternative =>
    some (.slots ((children.filterMap Fragment.slot?).map fun slot =>
      { slot with simultaneous := alternative == 0 }))
  | .slotDefinition, _ => readSlot false children
  | .slotName, _ => do
    return .slotName (← (← children.head?).name?) (children.findSome? Fragment.type?)
  | .lazySlot, _ => do
    match ← readSlot true children with
    | .slot slot => return .member (.lazySlot slot)
    | _ => none
  | .method, _ => do
    let (pattern, returnType, whereClause) ← children.findSome? fun fragment =>
      match fragment with
      | .patternWithTypes pattern returnType whereClause => some (pattern, returnType, whereClause)
      | _ => none
    return .member (.method ⟨children.findSome? Fragment.accessModifier?, pattern, returnType,
      whereClause, ← children.findSome? Fragment.codeBody?⟩)
  | .messagePattern, _ => do
    return .patternWithTypes (← children.findSome? Fragment.pattern?)
      (children.findSome? Fragment.type?) (children.findSome? Fragment.whereClause?)
  | .keywordPattern, 0 => do return .pattern (← (← children.head?).pattern?)
  | .keywordPattern, _ => do
    return .pattern (.keyword (← keywordParts (children.filterMap (·.tokenText? .keyword))
      (children.filterMap Fragment.parameter?)) none)
  | .binaryPattern, _ =>
    match children with
    | [operator, parameter] => do
      return .pattern (.binary (← operator.text?) (← parameter.parameter?))
    | _ => none
  | .unaryPattern, _ => do
    return .pattern (.unary (← (← children.head?).name?)
      (children.findSome? Fragment.typeParameters?))
  | .parameter, _ => do
    return .parameter ⟨← (← children.head?).name?, children.findSome? Fragment.type?⟩
  | .returnType, _ => do return .type (← children.findSome? Fragment.type?)
  | .type, _ => do return .type (← children.findSome? Fragment.combined?)
  | .typeExpr, _ =>
    match children with
    | [term] => do return .typeList [← term.type?] []
    | [term, operator, .typeList operands operators] => do
      return .typeList ((← term.type?) :: operands) ((← operator.typeOperator?) :: operators)
    | _ => none
  | .typeTerm, _ =>
    match children with
    | factor :: primaries => do
      return .type (typeTerm (← factor.type?) (← readAll Fragment.typePrimary? primaries))
    | [] => none
  | .typeFactor, 0 => do return .type (.primary (← (← children.head?).typePrimary?))
  | .typeFactor, 3 => do return .type (.parenthesized (← children.findSome? Fragment.combined?))
  | .typeFactor, _ => do return .type (← (← children.head?).type?)
  | .typePrimary, _ => do
    return .typePrimary ⟨← (← children.head?).name?, children.findSome? Fragment.types?⟩
  | .typeArguments, _ => some (.types (children.filterMap Fragment.combined?))
  | .tupleType, _ => some (.type (.tuple (children.filterMap Fragment.combined?)))
  | .blockType, _ =>
    match children.findSome? fun fragment =>
        match fragment with
        | .blockArguments parameters result => some (parameters, result)
        | _ => none with
    | some (parameters, result) => some (.type (.block parameters result))
    | none => some (.type (.block [] (children.findSome? Fragment.type?)))
  | .nonEmptyBlockArgList, _ => do
    return .blockArguments (← children.findSome? Fragment.types?)
      (children.findSome? Fragment.type?)
  | .blockArgTypes, 0 =>
    match children with
    | [term, .types later] => do return .types ((← term.type?) :: later)
    | _ => none
  | .blockArgTypes, _ => do
    return .types ((← (← children.head?).type?) :: (children.findSome? Fragment.types?).getD [])
  | .keywordTerm, 0 => do
    let keyword ← (← children.head?).tokenText? .keyword
    return .type (.primary ⟨withoutTrailingColons keyword, none⟩)
  | .keywordTerm, _ =>
    match children with
    | factor :: rest => do
      let keyword ← (← rest.getLast?).tokenText? .keyword
      let primaries ← readAll Fragment.typePrimary? rest.dropLast
      return .type (.term (← factor.type?) (primaries ++ [⟨withoutTrailingColons keyword, none⟩]))
    | [] => none
  | .blockReturnType, _ => do return .type (← children.findSome? Fragment.combined?)
  | .classTypeParameters, 0 =>
    some (.typeParameters ⟨.angled, (children.filterMap Fragment.name?).map (⟨·, none⟩)⟩)
  | .classTypeParameters, _ => do return .typeParameters (← (← children.head?).typeParameters?)
  | .typeParameterDecl, _ =>
    some (.typeParameters ⟨.bracketed, children.filterMap Fragment.typeParameter?⟩)
  | .typeParameter, _ => do
    return .typeParameter ⟨← (← children.head?).name?, children.findSome? Fragment.combined?⟩
  | .selectorTypeParameters, _ =>
    some (.typeParameters ⟨.bracketed, (children.filterMap Fragment.name?).map (⟨·, none⟩)⟩)
  | .whereClause, _ => some (.whereClause ⟨children.filterMap Fragment.whereEntry?⟩)
  | .whereClauseEntry, 2 => do
    let keyword ← (← children.head?).tokenText? .setterKeyword
    return .whereEntry ⟨withoutTrailingColons keyword, none,
      ← children.findSome? Fragment.inference?⟩
  | .whereClauseEntry, _ => do
    return .whereEntry ⟨← (← children.head?).name?, children.findSome? Fragment.combined?,
      ← children.findSome? Fragment.inference?⟩
  | .setterBound, 0 => do return .typeList [← (← children.head?).type?] []
  | .setterBound, _ =>
    match children with
    | [term, operator, .typeList operands operators] => do
      return .typeList ((← term.type?) :: operands) ((← operator.typeOperator?) :: operators)
    | _ => none
  | .setterTerm, 0 => do
    let keyword ← (← children.head?).tokenText? .setterKeyword
    return .type (.primary ⟨withoutTrailingColons keyword, none⟩)
  | .setterTerm, _ =>
    match children with
    | factor :: rest => do
      let keyword ← (← rest.getLast?).tokenText? .setterKeyword
      let primaries ← readAll Fragment.typePrimary? rest.dropLast
      return .type (.term (← factor.type?) (primaries ++ [⟨withoutTrailingColons keyword, none⟩]))
    | [] => none
  | .inferenceExpr, _ => do return .inference (← (← children.head?).inference?)
  | .argInferenceExpr, _ => do
    return .inference (.argument (← children.findSome? Fragment.text?)
      (children.findSome? Fragment.inference?))
  | .receiverTypeInferenceExpr, _ => some (.inference .receiverType)
  | .returnTypeInferenceExpr, _ => do
    return .inference (.returnType (← children.findSome? Fragment.inference?))
  | .messageInferenceExpr, _ => do
    let selector ← children.findSome? fun fragment =>
      match fragment with
      | .selector selector => some selector
      | _ => none
    return .inference (.message selector (← children.findSome? Fragment.inference?))
  | .messageSelector, 0 =>
    some (.selector (.keyword (String.join (children.filterMap (·.tokenText? .keyword)))))
  | .messageSelector, 1 => do return .selector (.binary (← (← children.head?).text?))
  | .messageSelector, _ => do return .selector (.unary (← (← children.head?).name?))
  | .genericKeyword, _ =>
    match children with
    | name :: arguments :: _ => do return .genericKeyword (← name.name?) (← arguments.types?)
    | _ => none
  | .genericKeywordMessage, _ => readGenericKeywordMessage children
  | .genericKeywordPattern, _ =>
    match children with
    | .genericKeyword name typeArguments :: rest => do
      let parts ← keywordParts (name :: rest.filterMap (·.tokenText? .keyword))
        (rest.filterMap Fragment.parameter?)
      return .pattern (.keyword parts (some typeArguments))
    | _ => none
  | .keywordArgument, _ => do return .expression (← keywordArgument children)
  | .codeBody, _ => do
    return .codeBody ⟨(children.findSome? Fragment.slots?).getD [],
      ← children.findSome? Fragment.statements?⟩
  | .statements, 0 => do return .statements [.returnExpression (← children.findSome? Fragment.expression?)]
  | .statements, 1 => do
    return .statements (.expression (← (← children.head?).expression?) ::
      (children.findSome? Fragment.statements?).getD [])
  | .statements, _ => some (.statements [])
  | .expression, _ => do
    let value ← (← children.getLast?).expression?
    let targets ← readAll (·.tokenText? .setterKeyword) children.dropLast
    return .expression (targets.foldr (fun target value =>
      .assignment (withoutTrailingColons target) value) value)
  | .sendExpression, 0 => do return .expression (.send none [← (← children.head?).message?])
  | .sendExpression, _ =>
    match children with
    | [primary] => do return .expression (← primary.expression?)
    | [primary, .messages messages none] => do
      return .expression (sendChain (← primary.expression?) messages)
    | [primary, .messages messages (some rest)] => do
      return .expression (← cascadeOn (← primary.expression?) messages rest)
    | _ => none
  | .messages, _ =>
    some (.messages (children.filterMap Fragment.message?) (children.findSome? Fragment.cascade?))
  | .unaryMessage, _ => readUnaryMessage children
  | .binaryMessage, _ => readBinaryMessage children
  | .classFactory, 0 => children.head?
  | .classFactory, _ => some (.patternWithTypes (.unary "extends" none) none none)
  | .clauseUnaryMessage, _ => readUnaryMessage children
  | .clauseBinaryMessage, _ => readBinaryMessage children
  | .clauseKeywordArgument, _ => do return .expression (← keywordArgument children)
  | .keywordMessage, 0 => do return .message (← (← children.head?).message?)
  | .keywordMessage, _ => readKeywordMessage children
  | .implicitKeywordMessage, 0 => readGenericKeywordMessage children
  | .implicitKeywordMessage, _ => readKeywordMessage children
  | .implicitGenericKeyword, _ =>
    match children with
    | name :: arguments :: _ => do return .genericKeyword (← name.name?) (← arguments.types?)
    | _ => none
  | .binaryOperator, 5 => do return .text (← (← children.head?).text?)
  | .binaryOperator, _ => do return .text (← (← children.head?).anyText?)
  | .doubleBarSelector, _ =>
    match children with
    | bars :: specials => do
      return .text (String.join ((← bars.anyText?) :: (← readAll Fragment.text? specials)))
    | [] => none
  | .specialToken, _ => do return .text (← (← children.head?).anyText?)
  | .cascade, _ => some (.cascade (children.filterMap Fragment.message?))
  | .primary, 0 => do
    return .expression (.name (← (← children.head?).name?) (children.findSome? Fragment.types?))
  | .primary, 1 => some (.expression (.self (children.findSome? Fragment.types?)))
  | .primary, 4 => do return .expression (← children.findSome? Fragment.expression?)
  | .primary, 5 => some (.expression (.super (children.findSome? Fragment.types?)))
  | .primary, _ => do return .expression (← (← children.head?).expression?)
  | .literal, 0 => do return .expression (.literal (numberLiteral (← (← children.head?).text?)))
  | .literal, 1 => do
    let text ← (← children.head?).anyText?
    return .expression (.literal (.string text (stringValue dialect text)))
  | .literal, 2 => do
    let text ← (← children.head?).anyText?
    return .expression (.literal (.symbol text (symbolValue dialect text)))
  | .literal, 3 => do return .expression (← (← children.head?).expression?)
  | .literal, 4 =>
    match children with
    | [.literalPattern pattern] => some (.expression (.pattern pattern))
    | _ => none
  | .literal, _ => do
    let typeArguments := children.findSome? Fragment.types?
    match ← (← children.head?).anyText? with
    | "true" => return .expression (.literal (.boolean true typeArguments))
    | "false" => return .expression (.literal (.boolean false typeArguments))
    | _ => return .expression (.literal (.nil typeArguments))
  | .number, _ => do return .text (String.join (← readAll Fragment.anyText? children))
  | .outerSend, _ =>
    match children with
    | _outer :: rest => do
      let (typeArguments, afterArguments) :=
        match rest with
        | .types types :: later => (some types, later)
        | other => (none, other)
      match afterArguments with
      | name :: later =>
        return .expression (.outer typeArguments (← name.name?) (later.findSome? Fragment.types?))
      | [] => none
    | [] => none
  | .tuple, _ => some (.expression (.tuple (children.filterMap Fragment.expression?)))
  | .block, _ => do
    return .expression (.block (children.filterMap Fragment.parameter?)
      (← children.findSome? Fragment.codeBody?))
  | .pattern, _ =>
    let (_, groups) := keywordGroups children
    if groups.isEmpty then
      match children.findSome? Fragment.patternLiteral? with
      | some literal => some (.literalPattern (.literal literal))
      | none => some (.literalPattern .wildcard)
    else some (.literalPattern (.keywords (patternKeywords groups)))
  | .patternLiteral, 0 => do
    return .patternLiteral (numberPatternLiteral (← (← children.head?).text?))
  | .patternLiteral, 1 => do
    let text ← (← children.head?).anyText?
    return .patternLiteral (.symbol text (symbolValue dialect text))
  | .patternLiteral, 2 => do
    let text ← (← children.head?).anyText?
    return .patternLiteral (.string text (stringValue dialect text))
  | .patternLiteral, _ => do
    match ← (← children.head?).expression? with
    | .tuple elements => return .patternLiteral (.tuple elements)
    | _ => none
  | .patternValue, 0 => some (.patternValue .wildcard)
  | .patternValue, 1 => do return .patternValue (.literal (← (← children.head?).patternLiteral?))
  | .patternValue, 2 =>
    match children with
    | [_, name] => do return .patternValue (.binding (← name.name?))
    | _ => none
  | .patternValue, _ =>
    match children with
    | [.literalPattern pattern] => some (.patternValue (.nested pattern))
    | _ => none
  | .objectLiteral, _ => none
  | .receiverClause, 0 => children.head?
  | .receiverClause, _ => do
    let receiver ← children.findSome? Fragment.name?
    let expression ← children.findSome? Fragment.expression?
    return .inheritanceClause ⟨some (.parenthesized expression), receiver,
      children.findSome? Fragment.types?, (children.findSome? Fragment.message?).toList⟩
  | .interpolation, _ =>
    some (.expression (.interpolation (interpolationParts
      (interpolationValues (children.filterMap Fragment.anyText?)) children)))

/-- What a node means, `malformed` where its children are no derivation's. -/
def buildNode (dialect : Dialect) (nonterminal : Nonterminal) (alternative : Nat)
    (children : List Fragment) : Fragment :=
  (readNode dialect nonterminal alternative children).getD .malformed

mutual

/-- What a tree means, its strings and symbols read in `dialect`: a
leaf its token's kind and spelling, a node what its alternative makes of
its children's meanings. -/
def DerivationTree.fragment (dialect : Dialect) : DerivationTree → Fragment
  | .leaf token => .token token.kind token.text
  | .node nonterminal alternative children =>
    buildNode dialect nonterminal alternative (children.fragmentsOnto dialect [])

/-- What the trees of a forest mean, in order, after the meanings
`read` holds in reverse: one tail call a sibling, so that the compiled
code is as deep as the tree's nesting and never as deep as a chain is
long, whose messages are one node's siblings. -/
def DerivationForest.fragmentsOnto (dialect : Dialect) :
    DerivationForest → List Fragment → List Fragment
  | .nil, read => read.reverse
  | .cons head tail, read => tail.fragmentsOnto dialect (head.fragment dialect :: read)

end

/-- What the trees of a forest mean, in order. -/
def DerivationForest.fragments (dialect : Dialect) (forest : DerivationForest) : List Fragment :=
  forest.fragmentsOnto dialect []

theorem DerivationForest.fragmentsOnto_eq (dialect : Dialect) :
    (forest : DerivationForest) → (read : List Fragment) →
      forest.fragmentsOnto dialect read = read.reverse ++ forest.fragmentsOnto dialect []
  | .nil, read => by simp [fragmentsOnto]
  | .cons head tail, read => by
    simp only [fragmentsOnto, fragmentsOnto_eq dialect tail (head.fragment dialect :: read),
      fragmentsOnto_eq dialect tail [head.fragment dialect]]
    simp

@[simp] theorem DerivationForest.fragments_nil (dialect : Dialect) :
    DerivationForest.nil.fragments dialect = [] := rfl

@[simp] theorem DerivationForest.fragments_cons (dialect : Dialect) (head : DerivationTree)
    (tail : DerivationForest) :
    (DerivationForest.cons head tail).fragments dialect =
      head.fragment dialect :: tail.fragments dialect := by
  simp [fragments, fragmentsOnto, fragmentsOnto_eq dialect tail [head.fragment dialect]]

@[simp] theorem DerivationTree.fragment_leaf (dialect : Dialect) (token : GrammarToken) :
    (DerivationTree.leaf token).fragment dialect = .token token.kind token.text := rfl

@[simp] theorem DerivationTree.fragment_node (dialect : Dialect) (nonterminal : Nonterminal)
    (alternative : Nat) (children : DerivationForest) :
    (DerivationTree.node nonterminal alternative children).fragment dialect =
      buildNode dialect nonterminal alternative (children.fragments dialect) := rfl

/-- The abstract syntax of a module's derivation tree, none for a tree
no derivation of a module has (`r[syntax.compilation-unit]`), its
strings and symbols read in the dialect its language id selects: the
id means the same read in either dialect, so the tree is read once in
Newspeak3 to learn the dialect and, where that is NewspeakNext, again in
it. -/
-- spec: syntax.compilation-unit
-- spec: syntax.language-id
def abstractOf (tree : DerivationTree) : Option Module :=
  match tree.fragment .newspeak3 with
  | .module module =>
    match module.dialect with
    | .newspeak3 => some module
    | .newspeakNext =>
      match tree.fragment .newspeakNext with
      | .module module => some module
      | _ => none
  | _ => none

/-- The abstract syntax of a code body's derivation tree in `dialect`,
none for a tree no derivation of a code body has (`r[syntax.code-body]`). -/
-- spec: syntax.code-body
def abstractCodeBodyOf (dialect : Dialect) (tree : DerivationTree) : Option CodeBody :=
  match tree.fragment dialect with
  | .codeBody body => some body
  | _ => none

/-! ## What layout does not change

`LayoutVariant first second`: the two trees differ only where the book
says that a difference changes nothing -- the whitespace and comments
between tokens, which the derivation tree keeps only in its leaves'
positions and joined bits (`r[syntax.whitespace-free]`); parentheses
around an expression standing where an expression stands
(`r[syntax.primary]`); and a dot after the last statement
(`r[syntax.statements]`), the last element of a tuple
(`r[syntax.tuple]`) or the last expression of a class header
(`r[syntax.class-header]`). -/

/-- An expression in parentheses where an expression stands: an
expression whose send is the parenthesized primary alone. -/
def parenthesized (opening closing : GrammarToken) (expression : DerivationTree) :
    DerivationTree :=
  .node .expression 0 (.cons (.node .sendExpression 1 (.cons (.node .primary 4
    (.cons (.leaf opening) (.cons expression (.cons (.leaf closing) .nil)))) .nil)) .nil)

mutual

/-- Two trees that differ only in their layout, where the book says it
changes nothing. -/
-- spec: syntax.whitespace-free
-- spec: syntax.primary
-- spec: syntax.statements
-- spec: syntax.tuple
-- spec: syntax.class-header
inductive LayoutVariant : DerivationTree → DerivationTree → Prop where
  /-- Two leaves of one kind and spelling, wherever they stand and
  whatever touches them (`r[syntax.whitespace-free]`). -/
  | leaf {first second : GrammarToken} (sameKind : first.kind = second.kind)
      (sameText : first.text = second.text) :
      LayoutVariant (.leaf first) (.leaf second)
  /-- Two nodes of one alternative whose children are variants. -/
  | node {nonterminal : Nonterminal} {alternative : Nat} {first second : DerivationForest}
      (children : ForestLayoutVariant first second) :
      LayoutVariant (.node nonterminal alternative first) (.node nonterminal alternative second)
  /-- An expression and the expression in parentheses
  (`r[syntax.primary]`). -/
  | parenthesized {opening closing : GrammarToken} {children : DerivationForest}
      (isOpening : opening.kind = .leftParenthesis)
      (isClosing : closing.kind = .rightParenthesis) :
      LayoutVariant (parenthesized opening closing (.node .expression 0 children))
        (.node .expression 0 children)
  /-- A return with a dot after it and without (`r[syntax.statements]`). -/
  | returnDot {expression : DerivationTree} {caret dot : GrammarToken}
      (isDot : dot.kind = .dot) :
      LayoutVariant
        (.node .statements 0 (.cons (.leaf caret) (.cons expression (.cons (.leaf dot) .nil))))
        (.node .statements 0 (.cons (.leaf caret) (.cons expression .nil)))
  /-- A last statement with a dot after it and without
  (`r[syntax.statements]`). -/
  | statementDot {expression : DerivationTree} {dot : GrammarToken}
      (isDot : dot.kind = .dot) :
      LayoutVariant
        (.node .statements 1 (.cons expression (.cons (.leaf dot)
          (.cons (.node .statements 2 .nil) .nil))))
        (.node .statements 1 (.cons expression .nil))
  /-- A tuple whose last element has a dot after it, and without
  (`r[syntax.tuple]`). -/
  | tupleDot {before : DerivationForest} {dot closing : GrammarToken} (isDot : dot.kind = .dot) :
      LayoutVariant (.node .tuple 0 (before.append (.cons (.leaf dot) (.cons (.leaf closing) .nil))))
        (.node .tuple 0 (before.append (.cons (.leaf closing) .nil)))
  /-- A class header whose last expression has a dot after it, and
  without (`r[syntax.class-header]`). -/
  | headerDot {before : DerivationForest} {dot : GrammarToken} (isDot : dot.kind = .dot) :
      LayoutVariant (.node .classHeader 0 (before.append (.cons (.leaf dot) .nil)))
        (.node .classHeader 0 before)
  | symm {first second : DerivationTree} (variant : LayoutVariant first second) :
      LayoutVariant second first
  | trans {first second third : DerivationTree} (left : LayoutVariant first second)
      (right : LayoutVariant second third) : LayoutVariant first third

/-- Two forests whose trees are variants, one for one. -/
inductive ForestLayoutVariant : DerivationForest → DerivationForest → Prop where
  | nil : ForestLayoutVariant .nil .nil
  | cons {first second : DerivationTree} {firstTail secondTail : DerivationForest}
      (head : LayoutVariant first second) (tail : ForestLayoutVariant firstTail secondTail) :
      ForestLayoutVariant (.cons first firstTail) (.cons second secondTail)

end

/-- An expression node means an expression or nothing. -/
theorem expression_fragment (dialect : Dialect) (children : List Fragment) :
    (∃ expression, buildNode dialect .expression 0 children = .expression expression) ∨
      buildNode dialect .expression 0 children = .malformed := by
  unfold buildNode
  cases reading : readNode dialect .expression 0 children with
  | none => exact .inr rfl
  | some fragment =>
    left
    simp only [readNode, Option.bind_eq_bind, Option.pure_def] at reading
    simp only [Option.bind_eq_some_iff, Option.some.injEq] at reading
    obtain ⟨_, _, value, _, targets, _, same⟩ := reading
    exact ⟨_, by rw [Option.getD_some, ← same]⟩

/-- Parentheses around an expression standing where an expression
stands change nothing it means (`r[syntax.primary]`). -/
-- spec: syntax.primary
theorem parenthesized_fragment (dialect : Dialect) (opening closing : GrammarToken)
    (children : DerivationForest) :
    (parenthesized opening closing (.node .expression 0 children)).fragment dialect =
      (DerivationTree.node .expression 0 children).fragment dialect := by
  simp only [parenthesized, DerivationTree.fragment_leaf, DerivationTree.fragment_node,
    DerivationForest.fragments_nil, DerivationForest.fragments_cons]
  rcases expression_fragment dialect (children.fragments dialect) with ⟨expression, inner⟩ | inner <;>
    rw [inner] <;> rfl

@[simp] theorem Fragment.expression?_token (kind : TokenKind) (spelling : String) :
    (Fragment.token kind spelling).expression? = none := rfl

@[simp] theorem Fragment.slots?_token (kind : TokenKind) (spelling : String) :
    (Fragment.token kind spelling).slots? = none := rfl

@[simp] theorem Fragment.statements?_token (kind : TokenKind) (spelling : String) :
    (Fragment.token kind spelling).statements? = none := rfl

theorem fragments_append (dialect : Dialect) :
    (first second : DerivationForest) →
      (first.append second).fragments dialect = first.fragments dialect ++ second.fragments dialect
  | .nil, _ => rfl
  | .cons _ tail, second => by
    simp only [DerivationForest.append, DerivationForest.fragments_cons, fragments_append dialect tail second,
      List.cons_append]

mutual

/-- Variants mean the same. -/
theorem LayoutVariant.fragment_eq {dialect : Dialect} {first second : DerivationTree} :
    LayoutVariant first second → first.fragment dialect = second.fragment dialect
  | .leaf sameKind sameText => by simp [sameKind, sameText]
  | .node children => by
    simp only [DerivationTree.fragment_node]
    rw [ForestLayoutVariant.fragments_eq children]
  | .parenthesized _ _ => parenthesized_fragment _ _ _ _
  | .returnDot _ => by
    simp only [DerivationTree.fragment_leaf, DerivationTree.fragment_node,
      DerivationForest.fragments_nil, DerivationForest.fragments_cons, buildNode, readNode,
      List.findSome?_cons, Fragment.expression?_token]
  | .statementDot _ => by
    simp only [DerivationTree.fragment_leaf, DerivationTree.fragment_node,
      DerivationForest.fragments_nil, DerivationForest.fragments_cons, buildNode, readNode]
    cases DerivationTree.fragment _ _ <;> rfl
  | .tupleDot _ | .headerDot _ => by
    simp [fragments_append, buildNode,
      readNode, List.filterMap_append, List.findSome?_append, List.filterMap_cons]
  | .symm variant => (LayoutVariant.fragment_eq variant).symm
  | .trans left right => (LayoutVariant.fragment_eq left).trans (LayoutVariant.fragment_eq right)

/-- Variant forests mean the same. -/
theorem ForestLayoutVariant.fragments_eq {dialect : Dialect} {first second : DerivationForest} :
    ForestLayoutVariant first second → first.fragments dialect = second.fragments dialect
  | .nil => rfl
  | .cons head tail => by
    simp only [DerivationForest.fragments_cons]
    rw [LayoutVariant.fragment_eq head, ForestLayoutVariant.fragments_eq tail]

end

/-- Two module trees differing only in their layout, where the book says
it changes nothing, have one abstract syntax
(`r[syntax.whitespace-free]`, `r[syntax.primary]`,
`r[syntax.statements]`, `r[syntax.tuple]`, `r[syntax.class-header]`). -/
-- spec: syntax.whitespace-free
-- spec: syntax.primary
-- spec: syntax.statements
-- spec: syntax.tuple
-- spec: syntax.class-header
theorem abstractOf_layout_free {first second : DerivationTree}
    (variant : LayoutVariant first second) : abstractOf first = abstractOf second := by
  simp only [abstractOf, LayoutVariant.fragment_eq (dialect := .newspeak3) variant,
    LayoutVariant.fragment_eq (dialect := .newspeakNext) variant]

/-- The same of a code body's trees. -/
-- spec: syntax.whitespace-free
-- spec: syntax.primary
-- spec: syntax.statements
-- spec: syntax.tuple
theorem abstractCodeBodyOf_layout_free {dialect : Dialect} {first second : DerivationTree}
    (variant : LayoutVariant first second) :
    abstractCodeBodyOf dialect first = abstractCodeBodyOf dialect second := by
  simp only [abstractCodeBodyOf, LayoutVariant.fragment_eq variant]

end FormalModel.Grammar
