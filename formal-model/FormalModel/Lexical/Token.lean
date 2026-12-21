/-!
# Tokens and the pieces of a text

The alphabet of the grammar (`docs/design/formal-model.md`, decision 2):
tokens that carry whether they touch the token before. A negative number
is no token -- `-4` is the binary selector `-` joined to the number `4`
-- so that the grammar, not the lexer, decides where a `-` is a sign and
no token is ever split. A text is read into pieces: tokens, whitespace
and comments, each between two UTF-8 byte offsets, the offsets
`ns-syntax` reports, so that the two lexers are compared position by
position.
-/

namespace FormalModel.Lexical

/-- The kinds of the book's tokens, one constructor each. The two kinds
of number and of string are kinds of their own, as the book states them
in rules of their own, because they are read differently afterwards: a
radix number's digits are checked against its radix, and only a
single-quoted string has an escape. A reserved word and `lazy` are
identifiers; the four words with tokens of their own are not. -/
-- spec: lex.identifier
-- spec: lex.keyword
-- spec: lex.setter-keyword
-- spec: lex.unreserved-words
-- spec: lex.binary-selector
-- spec: lex.punctuation
-- spec: lex.number
-- spec: lex.number.radix
-- spec: lex.number.sign
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.symbol
-- spec: lex.next.string.interpolation
-- spec: lex.longest-token
inductive TokenKind where
  | identifier
  | keyword
  | setterKeyword
  | binarySelector
  /-- `class`. -/
  | classWord
  /-- `public`. -/
  | publicWord
  /-- `protected`. -/
  | protectedWord
  /-- `private`. -/
  | privateWord
  /-- `(`. -/
  | leftParenthesis
  /-- `)`. -/
  | rightParenthesis
  /-- `[`. -/
  | leftBracket
  /-- `]`. -/
  | rightBracket
  /-- `{`. -/
  | leftBrace
  /-- `}`. -/
  | rightBrace
  /-- `^`. -/
  | caret
  /-- `.`. -/
  | dot
  /-- `;`. -/
  | semicolon
  /-- `:`. -/
  | colon
  /-- `|`. -/
  | bar
  /-- `||`. -/
  | doubleBar
  /-- `=`. -/
  | equals
  /-- `<`. -/
  | lessThan
  /-- `>`. -/
  | greaterThan
  /-- `::=`. -/
  | colonColonEquals
  /-- `<:`, the mixin application operator. -/
  | mixinOperator
  /-- `<-:`, the asynchronous send operator. -/
  | eventualSendOperator
  /-- A decimal number, without a sign: a number's sign
  (`lex.number.sign`) is a `-` token joined to it, which the projection
  onto `ns-syntax`'s tokens merges into one negative number (decision
  2). -/
  | decimalNumber
  /-- A radix number, which never follows a `-` that is a number's sign
  (`lex.number.sign`, `lex.number.radix`): `-16rFF` is `-`, the decimal
  number `16` and the identifier `rFF`. -/
  | radixNumber
  | singleQuotedString
  /-- A double-quoted string, the one-character string `"""` among
  them. -/
  | doubleQuotedString
  | symbol
  /-- The token that ends every sequence, empty, at the text's end. -/
  | endOfInput
  /-- In NewspeakNext, a string from its opening quote through the `\(`
  of its first interpolation (`lex.next.string.interpolation`). -/
  | stringHead
  /-- In NewspeakNext, a string's text from the `)` that closes an
  interpolation through the `\(` of the next one. -/
  | stringMiddle
  /-- In NewspeakNext, a string's text from the `)` that closes its last
  interpolation through its closing quote. -/
  | stringTail
  deriving DecidableEq, Repr

/-- The name of a token kind: its constructor's, spelled as written
here. The lexer's runner prints a token's kind under it, and the
differential run prints the model's side of a disagreement by it, so a
spelling is changed only together with theirs. -/
def TokenKind.name : TokenKind → String
  | .identifier => "identifier"
  | .keyword => "keyword"
  | .setterKeyword => "setterKeyword"
  | .binarySelector => "binarySelector"
  | .classWord => "classWord"
  | .publicWord => "publicWord"
  | .protectedWord => "protectedWord"
  | .privateWord => "privateWord"
  | .leftParenthesis => "leftParenthesis"
  | .rightParenthesis => "rightParenthesis"
  | .leftBracket => "leftBracket"
  | .rightBracket => "rightBracket"
  | .leftBrace => "leftBrace"
  | .rightBrace => "rightBrace"
  | .caret => "caret"
  | .dot => "dot"
  | .semicolon => "semicolon"
  | .colon => "colon"
  | .bar => "bar"
  | .doubleBar => "doubleBar"
  | .equals => "equals"
  | .lessThan => "lessThan"
  | .greaterThan => "greaterThan"
  | .colonColonEquals => "colonColonEquals"
  | .mixinOperator => "mixinOperator"
  | .eventualSendOperator => "eventualSendOperator"
  | .decimalNumber => "decimalNumber"
  | .radixNumber => "radixNumber"
  | .singleQuotedString => "singleQuotedString"
  | .doubleQuotedString => "doubleQuotedString"
  | .symbol => "symbol"
  | .endOfInput => "endOfInput"
  | .stringHead => "stringHead"
  | .stringMiddle => "stringMiddle"
  | .stringTail => "stringTail"

/-- No two kinds share a name, so a name read back names its kind. -/
theorem TokenKind.name_injective {kind other : TokenKind} (same : kind.name = other.name) :
    kind = other := by
  cases kind <;> cases other <;> first | rfl | (simp [TokenKind.name] at same)

/-- A token: its kind, the UTF-8 byte offsets of its first byte and past
its last, and whether it is joined -- true iff `start` equals the
previous token's `stop`, so false for the first token and for one that
whitespace or a comment separates from the token before. -/
-- spec: lex.longest-token
structure Token where
  kind : TokenKind
  start : Nat
  stop : Nat
  joined : Bool
  deriving DecidableEq, Repr

/-- A piece of a text: a token, a run of whitespace, or a comment, which
is a metadata comment or not. Whitespace and comments are kept, between
their offsets, so that the pieces of a text cover it end to end. -/
-- spec: lex.whitespace
-- spec: lex.comment.block
-- spec: lex.comment.line
-- spec: lex.comment.metadata
inductive Piece where
  | token (token : Token)
  | whitespace (start stop : Nat)
  | comment (start stop : Nat) (metadata : Bool)
  deriving DecidableEq, Repr

/-- The rules of the book the lexer refuses a text under, one
constructor each, so that a refusal's rule is decided by its constructor
and every case analysis over the rules is exhaustive. -/
-- spec: lex.source
-- spec: lex.comment.block
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.assignment-refused
-- spec: lex.literal-array-refused
-- spec: lex.symbol
-- spec: lex.next.number.separator
inductive RefusalRule where
  /-- `lex.source`: a character outside a comment and a string literal
  that begins no token, no whitespace and no comment; and a text past
  `u32` byte offsets, refused whole at its start. -/
  | source
  /-- `lex.comment.block`: an unterminated comment. -/
  | blockComment
  /-- `lex.string.single-quoted`: an unterminated single-quoted
  string. -/
  | singleQuotedString
  /-- `lex.string.double-quoted`: an unterminated double-quoted
  string. -/
  | doubleQuotedString
  /-- `lex.assignment-refused`: `:=`. -/
  | assignment
  /-- `lex.literal-array-refused`: `#(`. -/
  | literalArray
  /-- `lex.symbol`: a `#` that no symbol's form follows. -/
  | symbol
  /-- `lex.next.number.separator`: in NewspeakNext, a number a `_` no
  digit takes follows. -/
  | numberSeparator
  /-- `lex.next.string`: in NewspeakNext, a string that reaches the end
  of the text before its closing quote. -/
  | nextString
  /-- `lex.next.string.escape.invalid`: in NewspeakNext, a `\` in a
  string that begins none of its escapes. -/
  | nextStringEscapeInvalid
  /-- `lex.next.string.one-line`: in NewspeakNext, a line break in a
  string before its closing quote. -/
  | nextStringOneLine
  /-- `lex.next.string.multi-line`: in NewspeakNext, a `"""` no line
  break follows, a multi-line string that reaches the end of the text,
  and a `"""` after other text on its line. -/
  | nextStringMultiLine
  /-- `lex.next.string.indentation`: in NewspeakNext, a line of a
  multi-line string that its closing line's indentation does not
  begin. -/
  | nextStringIndentation
  /-- `lex.next.string.continuation`: in NewspeakNext, a continuation
  that ends a multi-line string's last line, before its closing line. -/
  | nextStringContinuation
  /-- `lex.next.string.raw`: in NewspeakNext, a raw string that reaches
  the end of the text before its closing delimiter. -/
  | nextStringRaw
  /-- `lex.next.string.raw.multi-line`: in NewspeakNext, a raw `"""` no
  line break follows, a multi-line raw string that reaches the end of
  the text, and its closing delimiter after other text on its line. -/
  | nextStringRawMultiLine
  /-- `lex.next.string.interpolation`: in NewspeakNext, an interpolation
  that the end of the text reaches before its closing `)`. -/
  | nextStringInterpolation
  /-- `lex.next.caret-refused`: in NewspeakNext, a `^`, which begins no
  token there. -/
  | nextCaretRefused
  deriving DecidableEq, Repr

/-- The book's identifier of a refusal's rule, the name `ns-syntax`
reports a lexer diagnostic under. -/
-- spec: lex.source
-- spec: lex.comment.block
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.assignment-refused
-- spec: lex.literal-array-refused
-- spec: lex.symbol
-- spec: lex.next.number.separator
-- spec: lex.next.string
-- spec: lex.next.string.escape.invalid
-- spec: lex.next.string.one-line
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.continuation
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.interpolation
-- spec: lex.next.caret-refused
def RefusalRule.identifier : RefusalRule → String
  | .source => "lex.source"
  | .blockComment => "lex.comment.block"
  | .singleQuotedString => "lex.string.single-quoted"
  | .doubleQuotedString => "lex.string.double-quoted"
  | .assignment => "lex.assignment-refused"
  | .literalArray => "lex.literal-array-refused"
  | .symbol => "lex.symbol"
  | .numberSeparator => "lex.next.number.separator"
  | .nextString => "lex.next.string"
  | .nextStringEscapeInvalid => "lex.next.string.escape.invalid"
  | .nextStringOneLine => "lex.next.string.one-line"
  | .nextStringMultiLine => "lex.next.string.multi-line"
  | .nextStringIndentation => "lex.next.string.indentation"
  | .nextStringContinuation => "lex.next.string.continuation"
  | .nextStringRaw => "lex.next.string.raw"
  | .nextStringRawMultiLine => "lex.next.string.raw.multi-line"
  | .nextStringInterpolation => "lex.next.string.interpolation"
  | .nextCaretRefused => "lex.next.caret-refused"

/-- No two rules share an identifier, so a refusal's identifier names
its rule. -/
theorem RefusalRule.identifier_injective {rule other : RefusalRule}
    (same : rule.identifier = other.identifier) : rule = other := by
  cases rule <;> cases other <;> first | rfl | (simp [RefusalRule.identifier] at same)

/-- A text refused: the book's rule that refuses it and the byte offset
at which the refusal stands. -/
-- spec: lex.source
-- spec: lex.assignment-refused
-- spec: lex.literal-array-refused
structure Refusal where
  rule : RefusalRule
  position : Nat
  deriving DecidableEq, Repr

/-! ## The words -/

/-- The book's six reserved words, in its order. Each is lexed as an
identifier; the grammar refuses one where it would name something. -/
-- spec: lex.reserved-words
def reservedWords : List String :=
  ["self", "super", "outer", "true", "false", "nil"]

-- spec: lex.reserved-words
def isReservedWord (word : String) : Bool :=
  reservedWords.contains word

/-- The book's words with tokens of their own, in its order, each with
its kind, so that a declaration is recognized by its first token. -/
-- spec: lex.unreserved-words
def wordsWithTokens : List (String × TokenKind) :=
  [("class", .classWord), ("public", .publicWord), ("protected", .protectedWord),
    ("private", .privateWord)]

/-- The kind a word is lexed as when it has a token of its own, none
when it is lexed as an identifier. -/
-- spec: lex.unreserved-words
def wordToken (word : String) : Option TokenKind :=
  (wordsWithTokens.find? (fun entry => entry.fst == word)).map Prod.snd

/-- The words NewspeakNext reserves beside the six, its table
`next-reserved-words`: `return`, lexed as an identifier as they are. -/
-- spec: lex.next.reserved-words
def nextReservedWords : List String := ["return"]

/-- `return` has no token of its own and is none of the six. -/
-- spec: lex.next.reserved-words
theorem next_reserved_words_have_no_token :
    nextReservedWords.all (fun word => wordToken word == none && !isReservedWord word) = true := by
  decide

-- spec: lex.reserved-words
theorem self_is_reserved : isReservedWord "self" = true := by decide
-- spec: lex.reserved-words
theorem super_is_reserved : isReservedWord "super" = true := by decide
-- spec: lex.reserved-words
theorem outer_is_reserved : isReservedWord "outer" = true := by decide
-- spec: lex.reserved-words
theorem true_is_reserved : isReservedWord "true" = true := by decide
-- spec: lex.reserved-words
theorem false_is_reserved : isReservedWord "false" = true := by decide
-- spec: lex.reserved-words
theorem nil_is_reserved : isReservedWord "nil" = true := by decide

/-- The table has six words, none twice, so the rows above are all of
it. -/
-- spec: lex.reserved-words
theorem reserved_words_are_six : reservedWords.length = 6 ∧ reservedWords.Nodup := by decide

/-- A reserved word has no token of its own: it is lexed as an
identifier. -/
-- spec: lex.reserved-words
theorem a_reserved_word_has_no_token_of_its_own :
    reservedWords.all (fun word => wordToken word == none) = true := by decide

-- spec: lex.unreserved-words
theorem class_has_a_token : wordToken "class" = some .classWord := by decide
-- spec: lex.unreserved-words
theorem public_has_a_token : wordToken "public" = some .publicWord := by decide
-- spec: lex.unreserved-words
theorem protected_has_a_token : wordToken "protected" = some .protectedWord := by decide
-- spec: lex.unreserved-words
theorem private_has_a_token : wordToken "private" = some .privateWord := by decide

/-- The table has four words, none twice and none reserved, so the rows
above are all of it. -/
-- spec: lex.unreserved-words
theorem words_with_tokens_are_four :
    wordsWithTokens.length = 4 ∧ (wordsWithTokens.map Prod.fst).Nodup ∧
      wordsWithTokens.all (fun entry => !isReservedWord entry.fst) = true := by
  decide

/-- `lazy` begins a declaration, yet is lexed as an identifier. -/
-- spec: lex.unreserved-words
theorem lazy_has_no_token : wordToken "lazy" = none ∧ isReservedWord "lazy" = false := by
  decide

/-! ## The punctuation -/

/-- The book's punctuation tokens, in its order, each with its kind. -/
-- spec: lex.punctuation
def punctuation : List (String × TokenKind) :=
  [("(", .leftParenthesis), (")", .rightParenthesis), ("[", .leftBracket),
    ("]", .rightBracket), ("{", .leftBrace), ("}", .rightBrace), ("^", .caret),
    (".", .dot), (";", .semicolon), (":", .colon), ("|", .bar), ("||", .doubleBar),
    ("=", .equals), ("<", .lessThan), (">", .greaterThan), ("::=", .colonColonEquals),
    ("<:", .mixinOperator), ("<-:", .eventualSendOperator)]

/-- The kind of the punctuation token spelled `spelling`, none when no
punctuation token is spelled so. -/
-- spec: lex.punctuation
def punctuationToken (spelling : String) : Option TokenKind :=
  (punctuation.find? (fun entry => entry.fst == spelling)).map Prod.snd

-- spec: lex.punctuation
theorem left_parenthesis_is_punctuation :
    punctuationToken "(" = some .leftParenthesis := by decide
-- spec: lex.punctuation
theorem right_parenthesis_is_punctuation :
    punctuationToken ")" = some .rightParenthesis := by decide
-- spec: lex.punctuation
theorem left_bracket_is_punctuation : punctuationToken "[" = some .leftBracket := by decide
-- spec: lex.punctuation
theorem right_bracket_is_punctuation : punctuationToken "]" = some .rightBracket := by decide
-- spec: lex.punctuation
theorem left_brace_is_punctuation : punctuationToken "{" = some .leftBrace := by decide
-- spec: lex.punctuation
theorem right_brace_is_punctuation : punctuationToken "}" = some .rightBrace := by decide
-- spec: lex.punctuation
theorem caret_is_punctuation : punctuationToken "^" = some .caret := by decide
-- spec: lex.punctuation
theorem dot_is_punctuation : punctuationToken "." = some .dot := by decide
-- spec: lex.punctuation
theorem semicolon_is_punctuation : punctuationToken ";" = some .semicolon := by decide
-- spec: lex.punctuation
theorem colon_is_punctuation : punctuationToken ":" = some .colon := by decide
-- spec: lex.punctuation
theorem bar_is_punctuation : punctuationToken "|" = some .bar := by decide
-- spec: lex.punctuation
theorem double_bar_is_punctuation : punctuationToken "||" = some .doubleBar := by decide
-- spec: lex.punctuation
theorem equals_is_punctuation : punctuationToken "=" = some .equals := by decide
-- spec: lex.punctuation
theorem less_than_is_punctuation : punctuationToken "<" = some .lessThan := by decide
-- spec: lex.punctuation
theorem greater_than_is_punctuation : punctuationToken ">" = some .greaterThan := by decide
-- spec: lex.punctuation
theorem colon_colon_equals_is_punctuation :
    punctuationToken "::=" = some .colonColonEquals := by decide
-- spec: lex.punctuation
theorem mixin_operator_is_punctuation : punctuationToken "<:" = some .mixinOperator := by decide
-- spec: lex.punctuation
theorem eventual_send_operator_is_punctuation :
    punctuationToken "<-:" = some .eventualSendOperator := by decide

/-- The list has eighteen tokens, no spelling and no kind twice, so the
rows above are all of it. -/
-- spec: lex.punctuation
theorem punctuation_is_eighteen_tokens :
    punctuation.length = 18 ∧ (punctuation.map Prod.fst).Nodup ∧
      (punctuation.map Prod.snd).Nodup := by
  decide

/-- `:=` is no punctuation: it is refused where it stands. -/
-- spec: lex.assignment-refused
theorem assignment_is_no_punctuation : punctuationToken ":=" = none := by decide

end FormalModel.Lexical
