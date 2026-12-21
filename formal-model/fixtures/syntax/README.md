# The syntax fixtures

Texts the grammar's differential run compares beside the repository's
modules (`docs/design/formal-model.md`, "The differential run"): a
refusal under every rule of the book's grammar a text can break, the
three kinds of header and ids no dialect has, the ordered choices, the
split `>` and the `-` beside a number of the plan's Review Focus 2, 3
and 5, and code bodies. Every one is accepted or refused alike by
`ns-syntax` and the reference parser, with the same abstract syntax or
under the same rule; the run fails otherwise. The modules are under
`modules/`; a code body is under `code-bodies/<dialect>/`, read in that
dialect. Each file is one line, its text and a line feed, written by
hand and formatted by no one. Below, each is written out where it is
short, and says what it pins and under which rule. A new fixture takes
the next number of its directory and a line here:
`xtask/src/syntax_differential.rs` holds this list to the files, one
entry a file in their order.

Refusals, one a rule of the book's grammar that a text can break; the
two gaps without a production (`syntax.gap.chain`,
`syntax.gap.class-expression`) are refused where nothing derives their
text, under the rule of where the derivation fails, as
`code-bodies/Newspeak3/body-008.ns` shows, and an object literal, which
NewspeakNext reads, under its own (`syntax.gap.object-literal`):

- `modules/text-001.ns`, `class A = () () x`: tokens after the module's
  class (`syntax.compilation-unit`).
- `modules/text-002.ns`, `Newspeak2 class A = () ()`: an unknown
  language id (`syntax.language-id.unknown`).
- `modules/text-003.ns`, `Newspeak3 public class A = () ()`: an access
  modifier on the module's class (`syntax.module-class-access`).
- `modules/text-004.ns`, `class nil = () ()`: a reserved word naming a
  class (`syntax.reserved-word`).
- `modules/text-005.ns`: a statement's primary and 128 parentheses, the
  129th level, refused at its entry (`syntax.nesting-limit`); the long
  inputs hold every kind at both depths (`xtask/src/long_inputs.rs`).
- `modules/text-006.ns`, `class A = () ( m = ( ^37r1 ) )`: a radix
  beyond 36 (`syntax.literal.number`).
- `modules/text-007.ns`, `class A () ()`: a class declaration without
  its `=` (`syntax.class-declaration`).
- `modules/text-008.ns`, `class A = Object new foo () ()`: a superclass
  clause of two messages (`syntax.inheritance-clause`; Review Focus 2's
  `Object new foo`).
- `modules/text-009.ns`, `class A = S <: 3 ()`: a mixin application to a
  number (`syntax.mixin-application`).
- `modules/text-010.ns`, `class A = ()`: a class header without the
  instance side (`syntax.class-body`).
- `modules/text-011.ns`, `class A = ( 1 2 ) ()`: two initializer
  expressions without a `.` between them (`syntax.class-header`).
- `modules/text-012.ns`, `class A = () ( 3 )`: a number among the
  instance side's members (`syntax.instance-side`).
- `modules/text-013.ns`, `class A = () () : ( 3 )`: a number among the
  class side's methods (`syntax.class-side`).
- `modules/text-014.ns`, `class A = ( | a ) ()`: a slot section left
  open (`syntax.slot-section`).
- `modules/text-015.ns`, `class A = ( | a = 1 | ) ()`: a slot's
  initializer without its `.` (`syntax.slot-definition`).
- `modules/text-016.ns`, `class A = () ( lazy a = 1 )`: a lazy slot's
  initializer without its `.` (`syntax.lazy-slot`).
- `modules/text-017.ns`, `class A = () ( m = ( ^1 ] ) )`: a method body
  closed by `]` (`syntax.method`).
- `modules/text-018.ns`, `class A = () ( foo: = ( ^1 ) )`: a keyword
  without its parameter (`syntax.message-pattern`).
- `modules/text-019.ns`, `class A = ( | x <List<E>> | ) ()`: a type of
  the form `List<E>`, which the canonical type grammar does not derive
  (`syntax.type`).
- `modules/text-020.ns`, `class A[3] = () ()`: a number as a class's
  type parameter (`syntax.type-parameters`).
- `modules/text-021.ns`, `class A = () ( foo where { E <: Object :: nil
  } = ( ^1 ) )`: a bound, `::` and a reserved word where an inference
  expression stands (`syntax.where-clause`).
- `modules/text-022.ns`, `class A = () ( m = ( . ^1 ) )`: a `.` that
  ends no statement (`syntax.statements`).
- `modules/text-023.ns`, `class A = () ( m = ( self foo:: 3 ) )`: a
  setter send after a receiver (`syntax.expression`).
- `modules/text-024.ns`, `class A = () ( m = ( self <-: ) )`: `<-:`
  without a message (`syntax.eventual-send`).
- `modules/text-025.ns`, `class A = () ( m = ( at: 1; foo ) )`: a
  cascade on a keyword send to the implicit receiver
  (`syntax.implicit-keyword-send`).
- `modules/text-026.ns`, `class A = () ( m = ( self; foo ) )`: a cascade
  after no message (`syntax.cascade`).
- `modules/text-027.ns`, `class A = () ( m = ( (1 2) ) )`: two
  expressions in one parenthesis (`syntax.primary`).
- `modules/text-028.ns`, `class A = () ( m = ( super ) )`: `super`
  without a message (`syntax.super`).
- `modules/text-029.ns`, `class A = () ( m = ( outer 3 ) )`: `outer`
  before a number (`syntax.outer.send`).
- `modules/text-030.ns`, `class A = () ( m = ( {1 2} ) )`: two tuple
  elements without a `.` between them (`syntax.tuple`).
- `modules/text-031.ns`, `class A = () ( m = ( [:x x] ) )`: a block
  parameter without its `|` (`syntax.block`).
- `modules/text-032.ns`, `class A = () ( m = ( <]> ) )`: a pattern of a
  `]` (`syntax.pattern`).

The headers: none, `Newspeak3` and `NewspeakNext`, with and without a
category, and ids no dialect has:

- `modules/text-033.ns`, `class A = () ()`: no language id: Newspeak3
  (`syntax.dialect`).
- `modules/text-034.ns`, `Newspeak3 class A = () ()`: `Newspeak3`
  (`syntax.language-id`).
- `modules/text-035.ns`, `NewspeakNext class A {} {}`: `NewspeakNext`,
  its own dialect (`syntax.dialect`).
- `modules/text-036.ns`, `NewspeakNext 'Category' class A {} { method m { return 1 } }`: `NewspeakNext` with a category and a method
  (`syntax.compilation-unit`).
- `modules/text-037.ns`, `Newspeak3 'Category' class A = () ()`:
  `Newspeak3` with a category (`syntax.compilation-unit`).
- `modules/text-038.ns`, `'Category' class A = () ()`: a category
  without a language id (`syntax.compilation-unit`).
- `modules/text-039.ns`, `newspeak3 class A = () ()`: a language id
  spelled in lower case, refused (`syntax.language-id.unknown`).
- `modules/text-040.ns`, `Newspeak4 'Category' class A = () ()`: an
  unknown id before a category (`syntax.language-id.unknown`).
- `modules/text-041.ns`, `class class A = () ()`: `class` as the
  language id (`syntax.language-id.unknown`).
- `modules/text-042.ns`, `public class A = () ()`: `public` as the
  language id: the module's class takes no access modifier, so it stands
  where an id does (`syntax.language-id.unknown`).
- `modules/text-043.ns`, `NewspeakNext public class A {} {}`: an
  access modifier on the module's class in NewspeakNext
  (`syntax.module-class-access`).

Review Focus 2: the ordered choices, each read as the book's prose reads
it:

- `modules/text-044.ns`, `class A = () ( lazy public = 1. )`: `lazy
  public = 1.`, no lazy slot and no method, as `syntax.lazy-slot` says,
  refused where the instance side meets it (`syntax.instance-side`).
- `modules/text-045.ns`, `class A = ( | public | ) ()`: `| public |` in
  a class header: the access modifier taken, no slot name after it
  (`syntax.slot-definition`).
- `modules/text-046.ns`, `class A = () ( m = ( | public | ^1 ) )`: `|
  public |` as a method's temporaries, refused the same way
  (`syntax.slot-definition`).
- `modules/text-047.ns`, `class A = () ( public = ( ^1 ) )`: `public = (
  ^1 )`: the access modifier taken and no message pattern after it, so
  no method, refused where the instance side meets it (`syntax.method`,
  `syntax.instance-side`).
- `modules/text-048.ns`, `class A = () ( m = ( ^[:x | || x + 1] ) )`:
  `[:x | || x + 1]`: the two bars an empty temporary section
  (`syntax.slot-section`).
- `modules/text-049.ns`, `class Pair = other = Object new () ()`: `class
  Pair = other = Object new () ()`: the factory `= other`
  (`syntax.class-declaration`).
- `modules/text-050.ns`, `class A = p = S foo bar () ()`: `class A = p =
  S foo bar () ()`: the superclass `p` sent `=`
  (`syntax.class-declaration`).
- `modules/text-051.ns`, `class A = p = S () ()`: `class A = p = S ()
  ()`: the factory `= p`, the superclass `S`
  (`syntax.class-declaration`).
- `modules/text-052.ns`, `class A = p = 3 () ()`: `class A = p = 3 ()
  ()`: the superclass `p` sent `= 3` (`syntax.class-declaration`).
- `modules/text-053.ns`, `class A = p = (S) foo () ()`: `class A = p =
  (S) foo () ()`: the superclass `p` sent `=`
  (`syntax.class-declaration`).
- `modules/text-054.ns`, `class A = p = nil () ()`: `class A = p = nil
  () ()`: the factory `= p`, its superclass a reserved word
  (`syntax.reserved-word`).
- `modules/text-055.ns`, `class A = p = (S) () ()`: `class A = p = (S)
  () ()`: the factory `= p` kept, a class body no member may begin after
  it (`syntax.compilation-unit`).
- `modules/text-056.ns`, `class A = Object new () ()`: `Object new` as a
  superclass clause, one message (`syntax.inheritance-clause`).

Review Focus 3: the closing `>` split from what touches it, and `>|` and
`>=` one selector elsewhere:

- `modules/text-057.ns`, `class A = ( | count <Integer>| ) ()`: a header
  slot's type touching the section's `|` (`syntax.closing-angle`).
- `modules/text-058.ns`, `class A = () ( m = ( | count <Integer>| ^count
  ) )`: a temporary's type touching the section's `|`
  (`syntax.closing-angle`).
- `modules/text-059.ns`, `class A = () ( m = ( ^[:count <Integer>|
  count] ) )`: a block parameter's type touching the block's `|`
  (`syntax.closing-angle`).
- `modules/text-060.ns`, `class A = ( | count <Integer>= 1. | ) ()`: a
  slot's type touching its `=` (`syntax.closing-angle`).
- `modules/text-061.ns`, `class A = ( || a <A>|| ) ()`: a type touching
  `||`, which closes the simultaneous section (`syntax.closing-angle`,
  `syntax.vertical-bar`).
- `modules/text-062.ns`, `class A = () ( run ^<Integer>= ( ^1 ) )`: a
  return type touching the method's `=` (`syntax.closing-angle`).
- `modules/text-063.ns`, `class A = () ( m = ( ^<x: <y: 1>> ) )`: a
  pattern in a pattern, `>>` two closers (`syntax.closing-angle`,
  `syntax.pattern`).
- `modules/text-064.ns`, `class A = () ( m = ( ^<x: <y: <z: 1>>> ) )`:
  three patterns nested, `>>>` three closers (`syntax.closing-angle`,
  `syntax.pattern`).
- `modules/text-065.ns`, `class A = () ( m = ( ^3 >| 4 ) )`: `>|`
  outside a closing position, one binary selector
  (`syntax.binary-operator`).
- `modules/text-066.ns`, `class A = () ( m = ( ^3 >= 4 ) )`: `>=`
  outside a closing position, one binary selector
  (`syntax.binary-operator`).

Review Focus 5: a `-` beside a number, and radix numbers out of range:

- `modules/text-067.ns`, `class A = () ( m = ( ^3 -4 ) )`: `3 -4`: the
  binary `-` and `4` (`syntax.literal.number`, `lex.number.sign`).
- `modules/text-068.ns`, `class A = () ( m = ( ^3-4 ) )`: `3-4`: the
  binary `-` and `4` (`lex.number.sign`).
- `modules/text-069.ns`, `class A = () ( m = ( ^{3. -4} ) )`: `{3. -4}`:
  the element `-4` (`syntax.literal.number`).
- `modules/text-070.ns`, `class A = () ( m = ( ^self foo: -4 ) )`: `foo:
  -4`: the argument `-4` (`syntax.literal.number`).
- `modules/text-071.ns`, `class A = () ( m = ( ^3 - -4 ) )`: `3 - -4`:
  the binary `-` and `-4` (`syntax.literal.number`).
- `modules/text-072.ns`, `class A = () ( m = ( ^-16rFF ) )`: `-16rFF`:
  the number `-16` sent `rFF` (`lex.number.radix`).
- `modules/text-073.ns`, `class A = () ( m = ( ^#(-1) ) )`: `#(-1)`: the
  literal array refused by the lexer (`lex.literal-array-refused`).
- `modules/text-074.ns`, `class A = () ( m = ( ^2r12 ) )`: a digit
  beyond radix 2 (`syntax.literal.number`).
- `modules/text-075.ns`, `class A = () ( m = ( ^16rZZ ) )`: letters
  beyond radix 16 (`syntax.literal.number`).
- `modules/text-076.ns`, `class A = () ( m = ( ^36rZZ ) )`: `Z`, a digit
  of radix 36 (`syntax.literal.number`).
- `modules/text-077.ns`, `class A = () ( m = ( ^1r0 ) )`: radix 1, below
  2 (`syntax.literal.number`).
- `modules/text-078.ns`, `class A = () ( m = ( ^2r-101 ) )`: a radix
  number's `-` after its `r` (`lex.number.radix`,
  `syntax.literal.number`).
- `modules/text-079.ns`, `class A = () ( m = ( ^-2r101 ) )`: `-2r101`:
  the number `-2` sent `r101` (`lex.number.radix`).
- `modules/text-080.ns`, `class A = () ( m = ( ^{16r-1.8e-2. 36rZ.Z.
  2r0.01. 1.50e-3. 007.0. 123456789012345678901234567890} ) )`: the
  values of numbers, a radix one's sign, fraction and exponent, a
  trailing and a leading zero, an integer beyond 64 bits
  (`semantics.literal.integer`, `semantics.literal.radix`).
- `modules/text-081.ns`, `class A = () ( m = ( ^{'it''s'. ''''.
  """. "it''s". ""} ) )`: the texts strings hold, a doubled quote
  read as one only in a single-quoted string, the one-character string
  `"""` and the empty one (`semantics.literal.string`).
- `modules/text-082.ns`, `class A = () ( m = ( ^{#'it''s'. #''''.
  #at:put:. #+. #||} ) )`: the texts symbols denote, a quoted one's
  doubled quote read as one (`semantics.literal.symbol`).
- `modules/text-083.ns`, `class A = () ( m = ( ^<x: 16r1.8 y: #'a''b'
  z: 'c''d'> ) )`: a pattern's literals with their values
  (`syntax.pattern`).
- `modules/text-084.ns`, `class A = B () () : ()`: an empty class side,
  read as absent (`syntax.class-side`, `semantics.class-side`).
- `modules/text-085.ns`, `class A = () ( class B = () () : () ) : ( (*
  a comment, layout *) )`: an empty class side on a nested class and one
  holding a comment alone, each read as absent (`syntax.class-side`).
- `modules/text-086.ns`, `class A = () ( m = ( ^{16r3e-1. 3r1.2.
  9007199254740993.0. 1e400. -1e-400. 3e-324. 1e99999999999999999999.
  -0.0} ) )`: floats rounded once from their exact values, a tie to
  even, an infinity, a negative zero, a subnormal and an exponent of
  twenty digits (`semantics.literal.float`,
  `semantics.literal.float.tie`, `semantics.literal.float.range`).
- `modules/text-087.ns`, `NewspeakNext class A {} { method m { return [1_000. 1_6rF_F. 0xFF_FF. 3 -0x1F. -0b1_0. 0o1_7. 2.5e1_0. 1_0.0_5] } }`:
  NewspeakNext's numbers valued without their separators and with their
  base prefixes as radixes, a prefixed number after a sign and after an
  operand (`lex.next.number.separator`, `lex.next.number.prefix`,
  `semantics.literal.integer`).
- `modules/text-088.ns`, `NewspeakNext class A {} { method m { return 4_0r1 } }`:
  a radix of 40 spelled with a separator, refused as `40r1` is
  (`syntax.literal.number`).
- `modules/text-089.ns`, `class A = () ( m = ( ^1_000 + 0x1F ) )`: the
  same spellings in Newspeak3, numbers followed by unary sends
  (`lex.number`).
- `modules/text-090.ns`, `NewspeakNext class A {} { method m { return {:x | || t = x. || t} } }`:
  a closure's parameters ended by `|` and its temporaries a simultaneous
  section between two `||` (`syntax.next.slot-section`,
  `syntax.next.block`).
- `modules/text-091.ns`, `NewspeakNext class A {} { method ||| other { return other } }`:
  a binary method `|||`, one selector in NewspeakNext
  (`lex.next.binary-selector`).
- `modules/text-092.ns`, `class A = () ( ||| other = ( ^other ) )`: the
  same method in Newspeak3, `||` and `|` joined into one selector
  (`syntax.double-bar-selector`).
- `modules/text-093.ns`, `NewspeakNext class A extends S <: M {}`: no
  mixin operator in NewspeakNext, `<` and `:` two tokens, refused at
  the `<` after the superclass clause (`lex.next.binary-selector`,
  `syntax.next.inheritance-clause`).
- `modules/text-094.ns`, `NewspeakNext class A {} { method m { return {:x <A>||| x} } }`:
  no closing `>` split off the selector `>|||`, since a closing `>`
  splits no token in NewspeakNext, refused where the type's `>` is
  expected (`syntax.next.closing-angle`).
- `modules/text-095.ns`, `class A = () ( m = ( ^[:x <A>||| x] ) )`: the
  same in Newspeak3, the rest read as `||` and `|`
  (`syntax.closing-angle`, `syntax.vertical-bar`).
- `modules/text-096.ns`, `NewspeakNext class A {} { method m { return {:x <A>|| t | t} } }`:
  no closing `>` split off `>||` in NewspeakNext, which splits no token,
  refused where the type's `>` is expected
  (`syntax.next.closing-angle`).
- `modules/text-097.ns`, a NewspeakNext method answering a tuple of
  strings and symbols with escapes, of either quote: their values are
  the characters the escapes name (`lex.next.string.escape`,
  `lex.next.symbol.quoted`, `semantics.literal.string`).
- `modules/text-098.ns`, `class A = () ( m = ( ^{'a\n'. 'it''s'. "\"} )
  )`: the same in Newspeak3, a `\` read as itself and a doubled quote
  as one (`lex.string.single-quoted`, `lex.string.one-character`).
- `modules/text-099.ns`, `NewspeakNext class A {} { method m { return '\q' } }`:
  an unknown escape, refused (`lex.next.string.escape.invalid`).
- `modules/text-100.ns`, a NewspeakNext method answering a multi-line
  string: its value its lines without the closing line's indentation,
  an empty line among them, two joined by a continuation
  (`lex.next.string.multi-line`, `lex.next.string.indentation`,
  `lex.next.string.continuation`, `semantics.literal.string`).
- `modules/text-101.ns`, the same written with carriage returns and
  line feeds, indented by tabs, a blank line of spaces the indentation
  does not begin: each line break of the value a line feed
  (`lex.next.string.line-ending`, `lex.next.string.indentation`).
- `modules/text-102.ns`, a multi-line string with a line indented less
  than its closing line, refused (`lex.next.string.indentation`).
- `modules/text-103.ns`, a multi-line string whose continuations have
  spaces and tabs before their line breaks, the string `'ab c'`
  (`lex.next.string.continuation`, `semantics.literal.string`).
- `modules/text-104.ns`, a NewspeakNext method answering raw strings,
  their values what stands between their delimiters, every `\\` its own
  and a `"` that fewer `#` than the opening's follow inside
  (`lex.next.string.raw`, `semantics.literal.string`).
- `modules/text-105.ns`, a NewspeakNext method answering a multi-line raw
  string: its value its lines without the closing line's indentation, a
  `\\` at a line's end no continuation and a `"""` that no `#` follows
  standing in it (`lex.next.string.raw.multi-line`,
  `lex.next.string.indentation`, `semantics.literal.string`).
- `modules/text-106.ns`, a raw string the source ends in before its
  closing delimiter, refused (`lex.next.string.raw`).
- `modules/text-107.ns`, a multi-line raw string with a line indented
  less than its closing line, refused (`lex.next.string.indentation`).
- `modules/text-108.ns`, `NewspeakNext class A {} { method m { return 'a\\(x)b' } }`:
  an interpolated string, its texts `a` and `b` around its expression
  (`syntax.next.interpolation`, `lex.next.string.interpolation`).
- `modules/text-109.ns`, `NewspeakNext class A {} { method m { return 'a\\((x`: an
  interpolation the source ends in, refused where its one-line string
  goes on to the end of the text (`lex.next.string.one-line`).
- `modules/text-110.ns`, `NewspeakNext class A {}`: a class body
  without its instance side's braces, refused
  (`syntax.next.class-body`).
- `modules/text-111.ns`, `NewspeakNext class A {} { method m { return 1 ) }`: a
  method body closed by a `)`, refused (`syntax.next.method`).
- `modules/text-112.ns`, `NewspeakNext class A {} { method m { return {:x x} } }`: a
  closure's parameters without their bar, refused (`syntax.next.block`).
- `modules/text-113.ns`, `NewspeakNext class A {} { method m { return [1 2] } }`: a
  tuple's elements without a dot between them, refused
  (`syntax.next.tuple`).
- `modules/text-114.ns`, `NewspeakNext class A {} { method m { return x [1. 2] } }`:
  a `[` after a name read as type arguments, never a tuple, refused
  (`syntax.next.type-arguments`, `syntax.type`).
- `modules/text-115.ns`, `NewspeakNext class A { | a = [1. 2]. | a } { method m: x { return {:y | y} value: x } method n { return List[E] new } } : { method make { return self new } }`: a class body's three groups in braces, methods without `=`, a
  closure, tuples and type arguments (`syntax.next.class-body`,
  `syntax.next.method`, `syntax.next.block`, `syntax.next.tuple`,
  `syntax.next.type-arguments`).
- `modules/text-116.ns`, `NewspeakNext class A {} { method m { return (x: {) } }`:
  a closure's body met by a `)`, where no statement begins, refused
  where its `}` is expected (`syntax.next.block`).
- `modules/text-117.ns`, `NewspeakNext class A {} { method foo { return `, then 128
  closures nested in one another -- a run of 128 `{`, the class's and
  the method's braces before it not counted -- and `) } }`: closures
  nested as deep as the limit allows, the innermost met by a `)`, where
  no statement begins, refused where its `}` is expected
  (`syntax.next.block`, `syntax.nesting-limit`).
- `modules/text-118.ns`, the same with the closures nested 129 deep, a
  run of 129 `{`, refused at the level past the limit
  (`syntax.nesting-limit`).
- `modules/text-119.ns`, `NewspeakNext class A { `, then 128 closures
  nested in one another -- a run of 128 `{`, the header's own brace
  not counted -- and `) } {}`: the same in a class header's
  initializer, refused where the innermost closure's `}` is expected
  (`syntax.next.block`, `syntax.nesting-limit`).
- `modules/text-120.ns`, the same with the closures nested 129 deep, a
  run of 129 `{` (`syntax.nesting-limit`).
- `modules/text-121.ns`, `NewspeakNext class A x: a extends S new: a with M1 m: a with M2 n: a {} {}`:
  the factory `x:` after the class's name, the superclass clause after
  `extends` and each mixin application after `with`, each clause's
  keyword argument ended by the next `with`
  (`syntax.next.class-declaration`, `syntax.next.inheritance-clause`,
  `syntax.next.mixin-application`).
- `modules/text-122.ns`, `NewspeakNext class A {} { class B extends S with M. }`:
  a nested mixin application without a body of its own, ended by its
  `.` (`syntax.next.mixin-application`).
- `modules/text-123.ns`, `NewspeakNext class A extends S new: a + b with M {} {}`:
  `with` after a binary message of the clause's keyword argument, which
  it ends as it ends a unary message's place
  (`syntax.next.inheritance-clause`).
- `modules/text-124.ns`, `NewspeakNext class A extends S new: (a with) with M {} {}`:
  `with` inside the argument's parentheses a unary message, the one
  after them the mixin application's (`syntax.next.inheritance-clause`).
- `modules/text-125.ns`, `NewspeakNext class A () ()`:
  Newspeak3's class body without `=`, refused at the `(` where a
  factory pattern, `extends` or a class body's `{` is expected
  (`syntax.next.class-declaration`).
- `modules/text-126.ns`, `NewspeakNext class A extends S with M`:
  mixin applications ended by neither `.` nor a class body, refused at
  the end of input (`syntax.next.mixin-application`).
- `modules/text-127.ns`, `NewspeakNext class A = S {} {}`:
  an `=` after the class's name, which begins the binary factory
  pattern `=` with the parameter `S`, and no superclass clause
  (`syntax.next.class-declaration`).
- `modules/text-128.ns`, `NewspeakNext class A extends S foo bar {} {}`:
  a superclass clause sending two messages, refused at the second
  (`syntax.next.inheritance-clause`).
- `modules/text-129.ns`, `NewspeakNext class A {} { method class { return 1 } class Inner {} {} public method class { return 2 } method lazy { return 3 } }`:
  `class` before a `{` a method's unary pattern and before a name a
  nested class, an access modifier before it alike, and `lazy` before a
  `{` a method (`syntax.next.unreserved-word`).
- `modules/text-130.ns`, `NewspeakNext class A extends {} {}`: `extends`
  before a `{`, the factory's unary pattern, and the superclass `Object`
  (`syntax.next.unreserved-word`, `syntax.next.class-declaration`).
- `modules/text-131.ns`, `NewspeakNext class A extends extends S {} {}`:
  the superclass clause `extends S`, a class named `extends` sent `S`
  (`syntax.next.unreserved-word`).
- `modules/text-132.ns`, `NewspeakNext class A extends extends {} {}`:
  the superclass named `extends` (`syntax.next.unreserved-word`).
- `modules/text-133.ns`, `NewspeakNext class A extends S with {} {}`:
  `with` before a `{`, the clause's unary message
  (`syntax.next.unreserved-word`, `syntax.next.inheritance-clause`).
- `modules/text-134.ns`, `NewspeakNext class A extends S with M with {} {}`:
  the mixin application `M with`, its clause sending `with`
  (`syntax.next.unreserved-word`, `syntax.next.mixin-application`).
- `modules/text-135.ns`, `NewspeakNext class A extends S with with M {} {}`:
  a mixin application of a class named `with`, sent `M`
  (`syntax.next.unreserved-word`).
- `modules/text-136.ns`, `NewspeakNext class A extends object {} {}`:
  `object` before a `{` where a clause's name stands, which is no
  primary, a name (`syntax.next.unreserved-word`).
- `modules/text-137.ns`, `NewspeakNext class A {} { method m { object foo. return object } }`:
  `object` before a name and before a `}`, a name
  (`syntax.next.unreserved-word`).
- `modules/text-138.ns`, `NewspeakNext class A {} { method m { return object {} {} } }`:
  an object literal, refused (`syntax.gap.object-literal`).
- `modules/text-139.ns`, `NewspeakNext class A {} { method m { return object extends P {} {} } }`:
  an object literal with a superclass, refused
  (`syntax.gap.object-literal`).
- `modules/text-140.ns`, `NewspeakNext class A extends S new: object {} {}`:
  `object` before a `{` as the clause's keyword argument, an object
  literal, refused (`syntax.next.unreserved-word`,
  `syntax.gap.object-literal`).
- `modules/text-141.ns`, `NewspeakNext class A {} { method m { return `, 127 `(`,
  `object`, 127 `)` and ` } }`: `object` a name at the 128th level
  (`syntax.next.unreserved-word`, `syntax.nesting-limit`).
- `modules/text-142.ns`, the same with `object {} {}` inside, an object
  literal at the 128th level, refused (`syntax.gap.object-literal`).
- `modules/text-143.ns`, the same as `text-141.ns` with 128 `(`,
  refused at the 129th level (`syntax.nesting-limit`).
- `modules/text-144.ns`, the same as `text-142.ns` with 128 `(`, the
  level refusing before the object literal does
  (`syntax.nesting-limit`).
- `modules/text-145.ns`, `NewspeakNext class A {} { `, 127 nested
  `class C extends {} { `, `class D extends S with {} {} `, and the
  braces closing them: factories `extends` and a message `with` in
  classes nested as deep as the limit allows
  (`syntax.next.unreserved-word`, `syntax.nesting-limit`).
- `modules/text-146.ns`, the same with 128 nested classes, refused at
  the level past the limit (`syntax.nesting-limit`).
- `modules/text-147.ns`, `NewspeakNext class A extends`, with no
  newline: `extends` at the end of input, which no `{` follows, a
  superclass clause without its name, refused
  (`syntax.next.inheritance-clause`).
- `modules/text-148.ns`, `NewspeakNext class A extends S with`, with no
  newline: `with` at the end of input, a mixin application without its
  clause, refused (`syntax.next.mixin-application`).
- `modules/text-149.ns`, `NewspeakNext class A {} { method m { return object`, with
  no newline: `object` at the end of input a name, the method refused
  where its `}` is expected (`syntax.next.unreserved-word`,
  `syntax.next.method`).
- `modules/text-150.ns`, `NewspeakNext class A {} { method m { return object {`,
  with no newline: an object literal begun at the input's last token,
  refused (`syntax.gap.object-literal`).
- `modules/text-151.ns`, `NewspeakNext class A[K satisfies Comparable, V] {} { method m: p <[A. B]> -> <{:A :B | R}> where { E satisfies B:: arg 1 } { return p } }`: a bound after `satisfies`, a tuple type in brackets, a
  block type in braces and a where clause's bound
  (`syntax.next.type`, `syntax.next.type-parameters`,
  `syntax.next.where-clause`).
- `modules/text-152.ns`, `NewspeakNext class A {} { class
  Inner[satisfies satisfies satisfies] {} {} }`: `satisfies` the word
  after a type parameter's name and a name before and after it
  (`syntax.next.unreserved-word`, `syntax.next.type-parameters`).
- `modules/text-153.ns`, `NewspeakNext class A { | count <Integer> = 1. pair <[A. B]> | } { method m: p <{}> -> <[]> { return {:x <{R}> | x} } }`: a slot's
  type closed apart from its `=`, and the empty block and tuple types
  (`syntax.next.type`, `syntax.next.closing-angle`).
- `modules/text-154.ns`, `NewspeakNext class A {} { method m { return <x: <y: 1> > } }`: nested patterns closed with `> >` (`syntax.next.closing-angle`).
- `modules/text-155.ns`, `NewspeakNext class A { | count <Integer>= 1. |
  } {}`: a type's `>` touching the `=`, the binary selector `>=`
  refused where the `>` is expected (`syntax.next.closing-angle`).
- `modules/text-156.ns`, `NewspeakNext class A {} { method m { return <x: <y: 1>> } }`: nested patterns closed with `>>`, refused
  (`syntax.next.closing-angle`).
- `modules/text-157.ns`, `NewspeakNext class A <[K]>= {} {}`: Bracha
  §6's type parameters closed by `>=`, refused
  (`syntax.next.closing-angle`).
- `modules/text-158.ns`, `NewspeakNext class A[K <: C] {} {}`: a bound
  after `<:`, refused where the `]` is expected
  (`syntax.next.type-parameters`).
- `modules/text-159.ns`, `NewspeakNext class A {} { method m: p <T> where { E <: B:: arg 1 } { return p } }`: a where clause's bound after `<:`, refused
  (`syntax.next.where-clause`).
- `modules/text-160.ns`, `NewspeakNext class A {} { method m: p <[A. B}> { return p } }`: a tuple type closed by a `}`, refused
  (`syntax.next.type`).
- `modules/text-161.ns`, `NewspeakNext class A {} { method m: p <[:A | R]> { return p } }`: Newspeak3's block type, a tuple type whose first element is
  no type, refused where its `]` is expected (`syntax.next.type`).
- `modules/text-162.ns`, `NewspeakNext class A {} { method m: p <{:A:: B | R}> { return p } }`: a block type's parameter type followed by a setter
  keyword, no type, refused where the `}` is expected
  (`syntax.next.type`).
- `modules/text-163.ns`, `NewspeakNext class A { | x <Integer`, with no
  newline: a slot's type at the end of input, refused where its `>` is
  expected (`syntax.next.closing-angle`).
- `modules/text-164.ns`, `NewspeakNext class A {} { method m: p <{:A`, with no
  newline: a block type at the end of input, refused where its `}` is
  expected (`syntax.next.type`).
- `modules/text-165.ns`, `NewspeakNext class A[K satisfies`, with no
  newline: `satisfies` at the end of input, refused where its bound is
  expected (`syntax.next.type-parameters`, `syntax.type`).
- `modules/text-166.ns`, `NewspeakNext class A {} { method m: p <T> where { E satisfies`, with no newline: a where clause's `satisfies` at the end
  of input, refused (`syntax.next.where-clause`).
- `modules/text-167.ns`, `NewspeakNext class A { | x <`, 128 `{`, `A`,
  128 `}` and `> | } {}`: a slot's block types nested as deep as the
  limit allows (`syntax.next.type`, `syntax.nesting-limit`).
- `modules/text-168.ns`, the same with 129, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-169.ns`, `NewspeakNext class A[K satisfies `, 128 `[`,
  `A`, 128 `]` and `] {} {}`: a bound's tuple types nested as deep as
  the limit allows (`syntax.next.type-parameters`,
  `syntax.nesting-limit`).
- `modules/text-170.ns`, the same with 129, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-171.ns`, `NewspeakNext class A {} { method m: p <`, 128 `{:`,
  `A`, 128 `}` and `> { return p } }`: a parameter's block types nested as
  deep as the limit allows (`syntax.next.type`,
  `syntax.nesting-limit`).
- `modules/text-172.ns`, the same with 129, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-173.ns`, `NewspeakNext class A {} { method m -> <`, 128 `[`,
  `A`, 128 `]` and `> { } }`: a return type's tuple types nested as
  deep as the limit allows (`syntax.next.type`,
  `syntax.nesting-limit`).
- `modules/text-174.ns`, the same with 129, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-175.ns`, `NewspeakNext class A {} { method m: p <T> where { E
  satisfies `, 128 `(`, `A`, 128 `)` and `:: arg 1 } { ^p } }`: a where
  clause's bound nested as deep as the limit allows
  (`syntax.next.where-clause`, `syntax.nesting-limit`).
- `modules/text-176.ns`, the same with 129, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-177.ns`, `NewspeakNext class A {} { method m: p <{:at:}> { return p } }`: a block type's parameter list whose keyword `at:` no type follows,
  which derives nothing, refused where the `}` is expected at its first
  `:` (`syntax.next.type`).
- `modules/text-178.ns`, `NewspeakNext class A {} { method of[{:A] { } }`: a
  selector's type parameters holding a block type closed by `]`, refused
  under the label the generic keyword's type arguments throw
  (`syntax.next.type`, `syntax.message-pattern`).
- `modules/text-179.ns`, `NewspeakNext class A { || a = 1. b = a. || } { method ||| other { return {:x | | t | t:: x. t} } method || other { } method | other { } }`: a
  simultaneous section between two tokens `||`, a closure's parameters
  ending apart from its temporaries and binary methods named by bars
  (`syntax.next.slot-section`, `syntax.next.vertical-bar`).
- `modules/text-180.ns`, `NewspeakNext class A {} { method m { return {:x || t | t} } }`: a `||` where a closure's parameters end, refused
  (`syntax.next.vertical-bar`, `syntax.next.block`).
- `modules/text-181.ns`, `NewspeakNext class A { | | a | | } {}`: two
  `|` apart, an empty sequential section and the initializer `a`
  followed by bars, refused (`syntax.next.slot-section`,
  `syntax.next.class-body`).
- `modules/text-182.ns`, `NewspeakNext class A { || a = 1. | } {}`: a
  simultaneous section closed by one `|`, refused
  (`syntax.next.slot-section`).
- `modules/text-183.ns`, `NewspeakNext class A {} { method m { | t || return t } }`:
  a sequential section closed by `||`, refused
  (`syntax.next.slot-section`, `syntax.next.vertical-bar`).
- `modules/text-184.ns`, `NewspeakNext class A { || a = 1.`, with no
  newline: a simultaneous section at the end of input, refused where
  its `||` is expected (`syntax.next.slot-section`).
- `modules/text-185.ns`, `NewspeakNext class A { | a`, with no newline:
  a sequential section at the end of input (`syntax.next.slot-section`).
- `modules/text-186.ns`, `NewspeakNext class A {} { method m { return {:x`, with no
  newline: a closure's parameters at the end of input, refused where
  their `|` is expected (`syntax.next.block`).
- `modules/text-187.ns`, `NewspeakNext class A {} { method m { return {:x |`, with no
  newline: a closure ended by the end of input (`syntax.next.block`).
- `modules/text-188.ns`, `NewspeakNext class A {} { method m { || a ||`, with
  no newline: a method's simultaneous temporaries closed at the end of
  input, refused where the method's `}` is expected
  (`syntax.next.method`).
- `modules/text-189.ns`, `NewspeakNext class A { || a = `, 127 `(`, `1`,
  127 `)` and `. || } {}`: a simultaneous section's initializer nested
  as deep as the limit allows (`syntax.next.slot-section`,
  `syntax.nesting-limit`).
- `modules/text-190.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-191.ns`, `NewspeakNext class A {} { method m { return `, 127
  `{:x | || a = `, `1`, 127 `. || a}` and ` } }`: closures each with a
  simultaneous section, nested as deep as the limit allows
  (`syntax.next.slot-section`, `syntax.nesting-limit`).
- `modules/text-192.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-193.ns`, `NewspeakNext class A { | a = `, 127 `(`, `1`,
  127 `)` and `. | } {}`: a sequential section's initializer nested as
  deep as the limit allows (`syntax.next.slot-section`,
  `syntax.nesting-limit`).
- `modules/text-194.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-195.ns`, `NewspeakNext class A {} { method m { return `, 127
  `{:x | `, `1`, 127 `}` and ` } }`: closures whose parameters end at a
  `|`, nested as deep as the limit allows (`syntax.next.block`,
  `syntax.nesting-limit`).
- `modules/text-196.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-197.ns`, `NewspeakNext class A {} { method m { | t = `, 127
  `(`, `1`, 127 `)` and `. | return t } }`: a temporary's initializer nested
  as deep as the limit allows (`syntax.next.slot-section`,
  `syntax.nesting-limit`).
- `modules/text-198.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-199.ns`, `Newspeak3 class A = ( | | a = 1. | | ) ( m = (
  ^[:x || t | t] ) )`: Newspeak3 still reads a `||` where a `|` is
  expected as two `|` (`syntax.vertical-bar`).
- `modules/text-200.ns`, `NewspeakNext class A {} { method m: x { return "x = \\(x)!"
  } }`: an interpolated string, its texts `x = ` and `!`
  (`syntax.next.interpolation`).
- `modules/text-201.ns`, a multi-line interpolated string written with
  carriage returns and line feeds, an interpolation whose keyword send
  spans a line break of its own: each line that begins in a text
  without the closing line's indentation, the text after the
  interpolation on its line as written, every line break a line feed
  (`syntax.next.interpolation`, `lex.next.string.indentation`,
  `lex.next.string.line-ending`).
- `modules/text-202.ns`, `NewspeakNext class A {} { method m { return 'a\\()b' } }`:
  an interpolation without its expression, refused
  (`syntax.next.interpolation`).
- `modules/text-203.ns`, `NewspeakNext class A {} { method m { return 'a\\(x 3)b' }
  }`: an interpolation's expression followed by no `)`, refused
  (`syntax.next.interpolation`).
- `modules/text-204.ns`, `NewspeakNext class A {} { method m { return `, 127
  `'\\(`, `x`, 127 `)'` and ` } }`: interpolated strings nested as deep
  as the limit allows, each a level (`syntax.next.interpolation`,
  `syntax.nesting-limit`).
- `modules/text-205.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-206.ns`, `NewspeakNext class W extends (platform ui)
  Panel {} {}`: a superclass clause's parenthesized receiver
  (`syntax.next.inheritance-clause.parenthesized`).
- `modules/text-207.ns`, `NewspeakNext class A extends S with (mixins
  at: 1) M[T] new: 1 {} {}`: a mixin application's parenthesized
  receiver, its type arguments and its message
  (`syntax.next.inheritance-clause.parenthesized`).
- `modules/text-208.ns`, `NewspeakNext class W extends () Panel {} {}`:
  parentheses holding no expression, refused
  (`syntax.next.inheritance-clause.parenthesized`).
- `modules/text-209.ns`, `NewspeakNext class W extends (a b) {} {}`: no
  name after the parentheses, refused
  (`syntax.next.inheritance-clause.parenthesized`).
- `modules/text-210.ns`, `NewspeakNext class W extends (a b {} {}`: the
  expression not closed by its `)`, refused
  (`syntax.next.inheritance-clause.parenthesized`).
- `modules/text-211.ns`, `NewspeakNext class A {} { method m { return object extends (a) P {} {} } }`: an object literal whose clause has a parenthesized
  receiver, refused where it begins (`syntax.gap.object-literal`,
  `syntax.next.object-literal`).
- `modules/text-212.ns`, `NewspeakNext class W extends (`, 127 `(`,
  `a`, 127 `)` and `) P {} {}`: the parentheses of the receiver open no
  level, the expression in them nested as deep as the limit allows
  (`syntax.next.inheritance-clause.parenthesized`,
  `syntax.nesting-limit`).
- `modules/text-213.ns`, the same with 128, refused at the level past
  the limit (`syntax.nesting-limit`).
- `modules/text-214.ns`, `Newspeak3 class A = () ( class W = (a b)
  Panel () () )`: Newspeak3 reads the parentheses as the class header,
  and the name where the instance side begins is refused
  (`syntax.class-body`).
- `modules/text-215.ns`, `NewspeakNext class W extends (a) true {} {}`:
  a reserved word naming the superclass after the parentheses, refused
  (`syntax.reserved-word`).
- `modules/text-216.ns`, `NewspeakNext class A {} { class W extends B
  with C at: super outer. }`: a reserved word as a unary message in a
  mixin application's message, refused (`syntax.reserved-word`).
- `modules/text-217.ns`, `NewspeakNext class A {} { class W extends B
  with C at: outer with arg. }`: the `with` after `outer` names the
  enclosing class, never the next mixin application
  (`syntax.next.mixin-application`, `syntax.outer.send`).
- `modules/text-218.ns`, `NewspeakNext class W extends B b with {} {}`:
  after the clause's message a `with` begins a mixin application even
  before a `{`, refused there (`syntax.next.mixin-application`).
- `modules/text-219.ns`, `NewspeakNext class A extends S with [ (x ] {}
  {}`: a `with` before type arguments that do not derive is a generic
  keyword committed at its `[`, refused there (`syntax.type`).
- `modules/text-220.ns`, `NewspeakNext class W extends (37r1) true {}
  {}`: a malformed number in the parentheses before a reserved word
  naming the superclass, refused at the number, the earlier
  (`syntax.literal.number`, `syntax.reserved-word`).
- `modules/text-221.ns`, `NewspeakNext class W extends (x foo: 37r1)
  self {} {}`: the same in a keyword argument
  (`syntax.literal.number`).
- `modules/text-222.ns`, `NewspeakNext class W extends S with (37r1)
  true {} {}`: the same in a mixin application's receiver
  (`syntax.literal.number`).
- `modules/text-223.ns`, `NewspeakNext class W extends (x) X with (37r1)
  true {} {}`: the same after a parenthesized superclass receiver
  (`syntax.literal.number`).
- `modules/text-224.ns`, `NewspeakNext class A {} { method m { return }
  }`: a return without its expression, refused at the `}`
  (`syntax.next.return`).
- `modules/text-225.ns`, `NewspeakNext class A {} { method m -> A { } }`:
  an arrow without its type in angle brackets, refused at `A`
  (`syntax.next.return-type`).
- `modules/text-226.ns`, `NewspeakNext class A {} { method m: return { }
  }`: `return` naming a parameter, refused (`syntax.reserved-word`).
- `modules/text-227.ns`, `NewspeakNext class A { | return = 1. | } {}`:
  `return` naming a slot, refused (`syntax.reserved-word`).
- `modules/text-228.ns`, `NewspeakNext class A {} { method m {
  (return[Integer]: 3) } }`: a generic keyword with no receiver never
  names `return`: no primary, refused where the expression is expected
  (`syntax.next.return`, `syntax.primary`).
- `modules/text-229.ns`, `NewspeakNext class A {} { method m { x::
  return[Integer]: 3 } }`: the same after a setter keyword, refused
  where the method's body goes on (`syntax.next.method`).
- `modules/text-230.ns`, `NewspeakNext class A {} { method m {
  return[Integer]: 3 } }`: at a statement's start the word begins a return
  of the tuple `[Integer]`, and the `:` is refused where the method's `}`
  is expected (`syntax.next.return`, `syntax.next.method`).
- `modules/text-231.ns`, `NewspeakNext class A new: x -> <A> {} { method -
  other -> <A> { return {:e | return other} } method return { return self
  return: (e return) } } : { method make -> <A> { return self
  return[Integer]: 3 } }`: a factory's return type, a binary method's, a
  non-local return, `return` as a method's name, a keyword and a unary
  message, a class side's method and a generic keyword after a receiver,
  accepted (`syntax.next.return`, `syntax.next.return-type`).
- `modules/text-232.ns`, `NewspeakNext class A {} { method method { return
  method } }`: `method` as a method's name and a name, accepted
  (`syntax.next.method`).
- `modules/text-233.ns`, `class A = () ( m = ( x foo; bar:: 3 ) )`: a
  setter keyword right after a cascade's `;` begins no cascade message,
  refused under the cascade's label before the expression's
  (`syntax.cascade`, `syntax.expression`).
- `modules/text-234.ns`, `NewspeakNext class A {} { method m { x foo;
  bar:: 3 } }`: the same in NewspeakNext (`syntax.cascade`).
- `modules/text-235.ns`, `NewspeakNext class A {} { method m {
  self[Integer]: 3. x:: nil[Integer]: 3 foo: 4. (true[Integer]: 3) } }`:
  reserved words other than `return` naming a generic keyword sent with no
  receiver, as in Newspeak3, accepted (`syntax.next.return`,
  `syntax.implicit-keyword-send`).

Code bodies, each read whole in the dialect its directory names
(`syntax.code-body`, `syntax.dialect`):

- `code-bodies/Newspeak3/body-001.ns`, `at: 1. ^2`: a keyword send to
  the implicit receiver and a return.
- `code-bodies/Newspeak3/body-002.ns`, `| x | x:: 3. ^x`: a temporary
  and a setter send.
- `code-bodies/Newspeak3/body-003.ns`, `1 +`: a binary selector without
  its argument (`syntax.code-body`).
- `code-bodies/Newspeak3/body-004.ns`, `^1 ]`: a `]` after a return
  (`syntax.code-body`).
- `code-bodies/Newspeak3/body-005.ns`, the empty text: the empty code
  body.
- `code-bodies/Newspeak3/body-006.ns`, `self foo; bar`: a cascade.
- `code-bodies/Newspeak3/body-007.ns`, `^[:x | x] value: 3`: a block
  sent `value:`.
- `code-bodies/Newspeak3/body-008.ns`, `class B = () ()`: a class
  declaration as an expression, a gap, refused where no primary derives
  it (`syntax.gap.class-expression`, `syntax.primary`).
- `code-bodies/Newspeak3/body-009.ns`, `3 nil`: a reserved word as a
  selector (`syntax.reserved-word`).
- `code-bodies/NewspeakNext/body-001.ns`, `return 1`: a return in
  NewspeakNext.
- `code-bodies/NewspeakNext/body-002.ns`, `| a <Integer> | a`: a typed
  temporary in NewspeakNext.
- `code-bodies/NewspeakNext/body-003.ns`, `return 1 ]`: a `]` after a return
  in NewspeakNext (`syntax.code-body`).
- `code-bodies/NewspeakNext/body-004.ns`, `outer A foo`: an `outer` send
  in NewspeakNext (`syntax.outer.send`).
- `code-bodies/NewspeakNext/body-005.ns`, `-0x1F + 1_0`: a negative
  prefixed number and a separated one in a NewspeakNext code body
  (`lex.next.number.prefix`, `lex.next.number.separator`).
- `code-bodies/NewspeakNext/body-006.ns`, `a ||| b ||= c |> d`: binary
  sends whose selectors begin with bars (`lex.next.binary-selector`).
- `code-bodies/NewspeakNext/body-007.ns`, `{:x ||| x}`: the selector
  `|||` where the bar after the parameters is expected, refused
  (`lex.next.binary-selector`, `syntax.vertical-bar`,
  `syntax.next.block`).
- `code-bodies/NewspeakNext/body-008.ns`, `'it\'s' , "\u{41}\t" , #"a
  b"`: strings and a quoted symbol with escapes in a NewspeakNext code
  body, valued by their escapes (`lex.next.string.escape`,
  `lex.next.symbol.quoted`).
- `code-bodies/NewspeakNext/body-009.ns`, `"""\n  a\n  """ , """\r"""`:
  multi-line strings in a NewspeakNext code body, the second without
  lines and so empty (`lex.next.string.multi-line`,
  `lex.next.string.line-ending`).
- `code-bodies/NewspeakNext/body-010.ns`, `r'\\n' , r#"a"b"# , r"""\n
  x\\\n  """`: raw strings in a NewspeakNext code body, a one-line one
  of each quote and a multi-line one, their `\\`s their own
  (`lex.next.string.raw`, `lex.next.string.raw.multi-line`).
- `code-bodies/NewspeakNext/body-011.ns`, `'a\\(x)b'`: an interpolated
  string in a NewspeakNext code body, its texts `a` and `b` around its
  expression (`syntax.next.interpolation`,
  `lex.next.string.interpolation`).
- `code-bodies/NewspeakNext/body-012.ns`, `return {:x | [x. 2]} value: 3`: a
  closure answering a tuple (`syntax.next.block`, `syntax.next.tuple`).
- `code-bodies/NewspeakNext/body-013.ns`, `{1. 2} value`: braces holding
  elements, a closure and never a tuple (`syntax.next.block`).
- `code-bodies/NewspeakNext/body-014.ns`, `return x at: [1. 2]`: a `[` after a
  keyword, a tuple (`syntax.next.type-arguments`, `syntax.next.tuple`).
- `code-bodies/NewspeakNext/body-015.ns`, `return 1 }`: a `}` after a return,
  which closes nothing in a code body standing alone, refused
  (`syntax.code-body`).
- `code-bodies/NewspeakNext/body-016.ns`, `return [`, then 127 closures
  nested in one another -- a run of 127 `{` -- and `)`: a tuple holding
  closures nested as deep as the limit allows, the tuple's level and
  the closures' 127 making 128, the innermost closure met by a `)`,
  refused where its `}` is expected (`syntax.next.block`,
  `syntax.nesting-limit`).
- `code-bodies/NewspeakNext/body-017.ns`, the same with the closures
  nested 128 deep, a run of 128 `{`, refused at the level past the
  limit (`syntax.nesting-limit`).
- `code-bodies/NewspeakNext/body-018.ns`, `return object`: `object` before
  the end of input, a name (`syntax.next.unreserved-word`).
- `code-bodies/NewspeakNext/body-019.ns`, `return object {`, with no newline:
  an object literal begun at the input's last token, refused
  (`syntax.gap.object-literal`).
- `code-bodies/NewspeakNext/body-020.ns`, `object extends`, with no
  newline: an object literal at a statement's start, refused
  (`syntax.gap.object-literal`).
- `code-bodies/NewspeakNext/body-021.ns`, `object := 1`: `object` a name
  before `:=`, refused as `x := 1` is (`syntax.next.unreserved-word`,
  `lex.assignment-refused`).
- `code-bodies/NewspeakNext/body-022.ns`, `return (object) foo: object`:
  `object` before a `)` and before the end of input, a name
  (`syntax.next.unreserved-word`).
- `code-bodies/NewspeakNext/body-023.ns`, `return <x: <y: 1> >`: nested
  patterns closed with `> >` (`syntax.next.closing-angle`).
- `code-bodies/NewspeakNext/body-024.ns`, `return <x: <y: 1>>`: nested
  patterns closed with `>>`, refused (`syntax.next.closing-angle`).
- `code-bodies/NewspeakNext/body-025.ns`, `return {:x <{:A | R}> | x}`: a
  closure's parameter of a block type (`syntax.next.type`).
- `code-bodies/NewspeakNext/body-026.ns`, `| t <[A. B]>| return t`: a
  temporary's type touching the closing bar, refused
  (`syntax.next.closing-angle`).
- `code-bodies/NewspeakNext/body-027.ns`, `return <x:`, with no newline: a
  pattern at the end of input, refused where its `>` is expected
  (`syntax.next.closing-angle`).
- `code-bodies/NewspeakNext/body-028.ns`, `return `, 127 `<x: `, `1` and 127
  ` >`: patterns nested as deep as the limit allows
  (`syntax.next.closing-angle`, `syntax.nesting-limit`).
- `code-bodies/NewspeakNext/body-029.ns`, the same with 128, refused at
  the level past the limit (`syntax.nesting-limit`).
- `code-bodies/NewspeakNext/body-030.ns`, `return {:x | | t | t:: x. t}`: a
  closure's parameters ending apart from its temporaries
  (`syntax.next.vertical-bar`).
- `code-bodies/NewspeakNext/body-031.ns`, `|| a = 1. b ::= a. || return b`: a
  simultaneous section between two tokens `||`
  (`syntax.next.slot-section`).
- `code-bodies/NewspeakNext/body-032.ns`, `| | a | | return a`: two `|` apart
  delimit no simultaneous section, refused (`syntax.next.slot-section`,
  `syntax.code-body`).
- `code-bodies/NewspeakNext/body-033.ns`, `|| return 1`: a `||` opens a
  simultaneous section, never an empty sequential one, refused
  (`syntax.next.slot-section`).
- `code-bodies/NewspeakNext/body-034.ns`, `return {:x | || x + 1}`: the same in
  a closure, refused where the `+` stands (`syntax.next.slot-section`).
- `code-bodies/NewspeakNext/body-035.ns`, `||`, with no newline: a
  simultaneous section at the end of input (`syntax.next.slot-section`).
- `code-bodies/NewspeakNext/body-036.ns`, `| t`, with no newline: a
  sequential section at the end of input (`syntax.next.slot-section`).
- `code-bodies/NewspeakNext/body-037.ns`, `return a || b ||| c | d`: bars as
  binary selectors (`syntax.next.vertical-bar`,
  `syntax.binary-operator`).
- `code-bodies/NewspeakNext/body-038.ns`, `return '\\(a)\\(b)'`: two
  interpolations, three empty texts (`syntax.next.interpolation`).
- `code-bodies/NewspeakNext/body-039.ns`, `return "a\\("b\\(c)d")e"`: an
  interpolated string in an interpolation (`syntax.next.interpolation`).
- `code-bodies/NewspeakNext/body-040.ns`, `return '\\(x. y)'`: statements in
  an interpolation, refused (`syntax.next.interpolation`).
- `code-bodies/NewspeakNext/body-041.ns`, `return '\\(a foo: 1; bar)\\(b::
  2)'`: a cascade and an assignment in interpolations
  (`syntax.next.interpolation`).
- `code-bodies/NewspeakNext/body-042.ns`, `return 3`: a code body's return
  (`syntax.next.return`).
- `code-bodies/NewspeakNext/body-043.ns`, `return`: a code body's return
  without its expression, refused (`syntax.next.return`).
