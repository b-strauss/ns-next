# The lexical fixtures

Texts the lexer's differential run compares beside the repository's
modules (`docs/design/formal-model.md`, "The differential run"): the
near ties the book decides, every lexical refusal, and characters no
module holds. Each file is the text's exact bytes (`.gitattributes`),
formatted by no one. Below, each is written with `\n`, `\r`, `\t`,
`\xNN` and `\u{NNNN}` for the characters a page does not show and `\\`
for a backslash, and says what it pins and under which rule of the book.
A new fixture takes the next number and a line here:
`xtask/src/lexer_differential.rs` holds this list to the files, one
entry a file in their order.

- `text-001.ns`, `a:=`: `:=` after an identifier, refused at the colon
  (`lex.assignment-refused`).
- `text-002.ns`, `x::=`: `::=` after an identifier, not the setter
  keyword `x::` before `=` (`lex.setter-keyword`).
- `text-003.ns`, `x:: y`: a setter keyword before a space
  (`lex.setter-keyword`).
- `text-004.ns`, `16r1F`: a radix number with an extended digit
  (`lex.number.radix`).
- `text-005.ns`, `16rZZ`: a radix number whose digits lie beyond its
  radix, read and left to the grammar (`lex.number.radix`).
- `text-006.ns`, `2r`: a radix with no digits: a number and the
  identifier `r` (`lex.number.radix`).
- `text-007.ns`, `1e`: an exponent with no digits: a number and the
  identifier `e` (`lex.number`).
- `text-008.ns`, `1.`: a point with no digits after it: a number and `.`
  (`lex.number`).
- `text-009.ns`, `x -4`: a `-` after a space before a digit: a sign
  (`lex.number.sign`).
- `text-010.ns`, `x-4`: a `-` after an identifier before a digit
  (`lex.number.sign`).
- `text-011.ns`, `3 - -4`: a binary selector `-` before a sign
  (`lex.number.sign`).
- `text-012.ns`, `>>`: a binary selector of two special characters
  (`lex.binary-selector`).
- `text-013.ns`, `|||`: `|||` as `||` and `|` (`lex.punctuation`).
- `text-014.ns`, `////`: four slashes: a line comment
  (`lex.comment.line`).
- `text-015.ns`, `""""`: the one-character string `"""` before an
  unclosed quote, refused at the fourth (`lex.string.double-quoted`).
- `text-016.ns`, `(* (* *)`: a nested block comment left open
  (`lex.comment.block`).
- `text-017.ns`, `'it''s'`: a doubled quote inside a single-quoted
  string (`lex.string.single-quoted`).
- `text-018.ns`, `'open`: a single-quoted string left open
  (`lex.string.single-quoted`).
- `text-019.ns`, `"open`: a double-quoted string left open
  (`lex.string.double-quoted`).
- `text-020.ns`, `(* open`: a block comment left open
  (`lex.comment.block`).
- `text-021.ns`, `#(1)`: the literal array `#(` refused
  (`lex.literal-array-refused`).
- `text-022.ns`, `# x`: `#` before a space, refused (`lex.symbol`).
- `text-023.ns`, `é`: a character outside ASCII outside a string or a
  comment, refused (`lex.source`).
- `text-024.ns`, `#||`: `#||`, one symbol (`lex.symbol`).
- `text-025.ns`, `#at:=`: a symbol of a keyword before `=`, refused at
  its colon (`lex.assignment-refused`).
- `text-026.ns`, `#at::`: a symbol of a keyword before `::`, which does
  not join it (`lex.symbol`).
- `text-027.ns`, `#at:put::`: a symbol of keywords whose last keyword is
  a setter keyword's start (`lex.symbol`).
- `text-028.ns`, `#at:put`: a symbol of a keyword before an identifier
  without a colon (`lex.symbol`).
- `text-029.ns`, `-16rFF`: a sign before a radix number: a number and an
  identifier (`lex.number.sign`).
- `text-030.ns`, `#-4`: a symbol of `-` before a digit (`lex.symbol`,
  `lex.number.sign`).
- `text-031.ns`, `<-4`: `<` before a sign: no `<-:` (`lex.punctuation`,
  `lex.number.sign`).
- `text-032.ns`, `16r-1F`: a radix number with a negative mantissa
  (`lex.number.radix`).
- `text-033.ns`, `1e-4`: a negative exponent (`lex.number`).
- `text-034.ns`, `-1.5e-3`: a signed number with a fraction and a
  negative exponent (`lex.number`, `lex.number.sign`).
- `text-035.ns`, `x::= 3`: `::=` after an identifier before a number
  (`lex.punctuation`).
- `text-036.ns`, `#'open`: a symbol's single-quoted string left open
  (`lex.symbol`, `lex.string.single-quoted`).
- `text-037.ns`, `$`: `$`, an ASCII character outside every token,
  refused (`lex.source`).
- `text-038.ns`, `\x0b`: a vertical tab, which is no whitespace, refused
  (`lex.source`, `lex.whitespace`).
- `text-039.ns`, `a\r\nb\rc`: a carriage return and a line feed together
  and a carriage return alone (`lex.whitespace`).
- `text-040.ns`, `\u{feff}name`: a byte-order mark at the start, refused
  (`lex.source`).
- `text-041.ns`, `'é' 𝔸`: a character of four bytes after a string of a
  two-byte one, refused at its byte (`lex.source`).
- `text-042.ns`, `#///`: `#` before a line comment, refused
  (`lex.symbol`).
- `text-043.ns`, `#|>`: a symbol of the binary selector `|>`
  (`lex.symbol`).
- `text-044.ns`, `"""`: the one-character string `"""`
  (`lex.string.one-character`).
- `text-045.ns`, `"a"b`: a double-quoted string before an identifier
  (`lex.string.double-quoted`).
- `text-046.ns`, `a|>b`: the binary selector `|>` between identifiers
  (`lex.binary-selector`).
- `text-047.ns`, `x--4`: a binary selector `-` before a sign, no space
  between (`lex.number.sign`).
- `text-048.ns`, `+-4`: `+` before a sign (`lex.number.sign`).
- `text-049.ns`, `1.e`: a point before a letter: a number, `.` and an
  identifier (`lex.number`).
- `text-050.ns`, `16r1F.AB`: a radix number with a fraction
  (`lex.number.radix`).
- `text-051.ns`, `16r1F.`: a radix number before a point with no digits
  (`lex.number.radix`).
- `text-052.ns`, `2r1e-1`: a radix number with a negative exponent
  (`lex.number.radix`).
- `text-053.ns`, `(*:tag: x*)`: a metadata comment
  (`lex.comment.metadata`).
- `text-054.ns`, `|=`: `|=`, one binary selector
  (`lex.binary-selector`).
- `text-055.ns`, `||=`: `||` before `=` (`lex.punctuation`).
- `text-056.ns`, `<:`: the mixin operator (`lex.punctuation`).
- `text-057.ns`, `<-:`: the eventual send operator (`lex.punctuation`).
- `text-058.ns`, `::`: two colons (`lex.punctuation`).
- `text-059.ns`, `:::=`: a colon before `::=` (`lex.punctuation`).
- `text-060.ns`, `a:b:c`: two keywords before an identifier
  (`lex.keyword`).
- `text-061.ns`, `#at:1x:`: a symbol of a keyword before a keyword that
  begins with a digit (`lex.symbol`).
- `text-062.ns`, `#at:1x`: a symbol of a keyword before a number and an
  identifier (`lex.symbol`).
- `text-063.ns`, `#a:_b:`: a symbol of two keywords, the second
  beginning with `_` (`lex.symbol`).
- `text-064.ns`, `#at:put::=`: a symbol of a keyword before an
  identifier and `::=` (`lex.symbol`).
- `text-065.ns`, `#|`: a symbol of `|` (`lex.symbol`).
- `text-066.ns`, `#|||`: a symbol of `|||` (`lex.symbol`).
- `text-067.ns`, `#||>`: a symbol of `||>` (`lex.symbol`).
- `text-068.ns`, `#-`: a symbol of `-` (`lex.symbol`).
- `text-069.ns`, `#--`: a symbol of `-` before `-`: a symbol's binary
  selector is one character (`lex.symbol`).
- `text-070.ns`, `#at::x`: a symbol of a keyword before `::x`
  (`lex.symbol`).
- `text-071.ns`, `#at:put:x`: a symbol of keywords before an identifier
  (`lex.symbol`).
- `text-072.ns`, `#at:put:`: a symbol of two keywords (`lex.symbol`).
- `text-073.ns`, `x:=`: `:=` after an identifier, refused
  (`lex.assignment-refused`).
- `text-074.ns`, `a::=`: `::=` after the identifier `a`
  (`lex.punctuation`).
- `text-075.ns`, `##`: `##`, refused (`lex.symbol`).
- `text-076.ns`, `#`: `#` alone, refused (`lex.symbol`).
- `text-077.ns`, `'abc`: an unclosed single-quoted string
  (`lex.string.single-quoted`).
- `text-078.ns`, `"abc`: an unclosed double-quoted string
  (`lex.string.double-quoted`).
- `text-079.ns`, `(* x`: an unclosed block comment
  (`lex.comment.block`).
- `text-080.ns`, `:=`: `:=` alone, refused (`lex.assignment-refused`).
- `text-081.ns`, `#(`: `#(` alone, refused
  (`lex.literal-array-refused`).
- `text-082.ns`, `3-4`: a `-` between two numbers, after a number: a
  binary selector (`lex.number.sign`).
- `text-083.ns`, `16r`: a radix with no digits after two
  (`lex.number.radix`).
- `text-084.ns`, `2e`: an exponent letter with no digits after `2`
  (`lex.number`).
- `text-085.ns`, `1.foo`: a point before an identifier (`lex.number`).
- `text-086.ns`, `1e-`: an exponent's sign with no digits
  (`lex.number`).
- `text-087.ns`, `(*\x0b:a: b*) x`: a vertical tab inside a comment,
  which makes it no metadata comment (`lex.comment.metadata`).
- `text-088.ns`, `a \x0b b`: a vertical tab between spaces, refused
  (`lex.source`).
- `text-089.ns`, `x::y`: a setter keyword before an identifier
  (`lex.setter-keyword`).
- `text-090.ns`, `#at:_:`: a symbol of keywords, one of them `_:`
  (`lex.symbol`).
- `text-091.ns`, `#_:`: a symbol of the keyword `_:` (`lex.symbol`).
- `text-092.ns`, `a:b:`: two keywords (`lex.keyword`).
- `text-093.ns`, `#a1:b2:`: a symbol of keywords with digits
  (`lex.symbol`).
- `text-094.ns`, `#at:put:1`: a symbol of keywords before a number
  (`lex.symbol`).
- `text-095.ns`, `\u{feff}x`: a byte-order mark before an identifier,
  refused (`lex.source`).
- `text-096.ns`, `:`: a colon alone (`lex.punctuation`).
- `text-097.ns`, `#:`: `#:`, refused (`lex.symbol`).
- `text-098.ns`, `#:=`: `#:=`, refused (`lex.symbol`).
- `text-099.ns`, `#::`: `#::`, refused (`lex.symbol`).
- `text-100.ns`, `#->`: a symbol of `->` (`lex.symbol`).
- `text-101.ns`, `#+///x`: a symbol of `+` before a line comment, which
  ends it (`lex.symbol`, `lex.comment.line`).
- `text-102.ns`, `#|//`: a symbol of `|//` (`lex.symbol`).
- `text-103.ns`, `#a:/// c`: a symbol of a keyword before a line comment
  (`lex.symbol`, `lex.comment.line`).
- `text-104.ns`, `a:1`: a keyword before a number (`lex.keyword`).
- `text-105.ns`, `x::1`: a setter keyword before a number
  (`lex.setter-keyword`).
- `text-106.ns`, `#at:put:1x:`: a symbol of keywords before a number and
  a keyword (`lex.symbol`).
- `text-107.ns`, `#_1:`: a symbol of the keyword `_1:` (`lex.symbol`).
- `text-108.ns`, `#a:B:`: a symbol of keywords, the second uppercase
  (`lex.symbol`).
- `text-109.ns`, `#a:9`: a symbol of a keyword before a digit
  (`lex.symbol`).
- `text-110.ns`, `#a::=`: a symbol of an identifier before `::=`
  (`lex.symbol`).
- `text-111.ns`, `#a:b::`: a symbol of a keyword before a setter keyword
  (`lex.symbol`).
- `text-112.ns`, `#a:b:=`: a symbol of keywords before `=`, refused at
  the colon (`lex.assignment-refused`).
- `text-113.ns`, `a:b::=`: a keyword before the identifier before `::=`
  (`lex.keyword`).
- `text-114.ns`, `#\x0c`: `#` before a form feed, refused
  (`lex.symbol`).
- `text-115.ns`, `a\x0cb`: a form feed between identifiers
  (`lex.whitespace`).
- `text-116.ns`, `#=`: a symbol of `=` (`lex.symbol`).
- `text-117.ns`, `#<`: a symbol of `<` (`lex.symbol`).
- `text-118.ns`, `#<:`: a symbol of `<` before a colon: no `<:` in a
  symbol (`lex.symbol`).
- `text-119.ns`, `#<-:`: a symbol of `<` before `-:` (`lex.symbol`).
- `text-120.ns`, `x<-:y`: the eventual send operator between identifiers
  (`lex.punctuation`).
- `text-121.ns`, `x<:y`: the mixin operator between identifiers
  (`lex.punctuation`).
- `text-122.ns`, `x <- 4`: `<` before `-` and a space: no `<-:`
  (`lex.punctuation`).
- `text-123.ns`, `#a:b:c`: a symbol of keywords before an identifier
  (`lex.symbol`).
- `text-124.ns`, `#'it''s'`: a symbol of a string with a doubled quote
  (`lex.symbol`).
- `text-125.ns`, `#"a"`: `#` before a double-quoted string, refused
  (`lex.symbol`).
- `text-126.ns`, `|x|`: bars around an identifier (`lex.punctuation`).
- `text-127.ns`, `||x||`: double bars around an identifier
  (`lex.punctuation`).
- `text-128.ns`, `|>`: the binary selector `|>` (`lex.binary-selector`).
- `text-129.ns`, `| >`: `|` and `>` apart (`lex.punctuation`).
- `text-130.ns`, `#2`: `#` before a digit, refused (`lex.symbol`).
- `text-131.ns`, `#é`: `#` before a character outside ASCII, refused
  (`lex.symbol`).
- `text-132.ns`, `"é"`: a character of two bytes in a double-quoted
  string (`lex.string.one-character`).
- `text-133.ns`, `'é'`: a character of two bytes in a single-quoted
  string (`lex.string.single-quoted`).
- `text-134.ns`, `(* é *)`: a character of two bytes in a block comment
  (`lex.comment.block`).
- `text-135.ns`, `/// é\nx`: a character of two bytes in a line comment
  (`lex.comment.line`).
- `text-136.ns`, `a//b`: `//` between identifiers: a binary selector,
  not a line comment (`lex.binary-selector`).
- `text-137.ns`, `a+///b`: `+` before a line comment, which ends the
  selector (`lex.binary-selector`, `lex.comment.line`).
- `text-138.ns`, `\t\n\r\x0c`: four of the book's whitespace characters
  alone (`lex.whitespace`).
- `text-139.ns`, `16r-FF`: a radix number with a negative mantissa of
  extended digits (`lex.number.radix`).
- `text-140.ns`, `16r-`: a radix's sign with no digits
  (`lex.number.radix`).
- `text-141.ns`, `16rFF.A`: a radix number with a fraction of extended
  digits (`lex.number.radix`).
- `text-142.ns`, `16rFF.`: a radix number before a point with no digits
  (`lex.number.radix`).
- `text-143.ns`, `1e5`: an exponent (`lex.number`).
- `text-144.ns`, `1.5e-3`: a fraction and a negative exponent
  (`lex.number`).
- `text-145.ns`, `1.5e-`: a fraction before an exponent's sign with no
  digits (`lex.number`).
- `text-146.ns`, `x-1.5`: a sign after an identifier before a fraction
  (`lex.number.sign`).
- `text-147.ns`, `36rZ`: the largest radix (`lex.number.radix`).
- `text-148.ns`, `37r1`: a radix beyond the largest, read and left to
  the grammar (`lex.number.radix`).
- `text-149.ns`, `99999999999999999999`: a number of twenty digits
  (`lex.number`).
- `text-150.ns`, `#at:_x:`: a symbol of keywords, one of them `_x:`
  (`lex.symbol`).
- `text-151.ns`, `` a`b ``: a backtick, an ASCII character outside every
  token, refused (`lex.source`).
- `text-152.ns`, `` '`' (*`*) "`" ``: a backtick in a single-quoted
  string, a block comment and a double-quoted string
  (`lex.string.single-quoted`, `lex.comment.block`,
  `lex.string.one-character`).
- `text-153.ns`, `\x00`: NUL outside a string or a comment, refused
  (`lex.source`).
- `text-154.ns`, `'\x00' (*\x00*)`: NUL in a string and in a comment
  (`lex.string.single-quoted`, `lex.comment.block`).
- `text-155.ns`, `a\x7f`: DEL after an identifier, refused
  (`lex.source`).
- `text-156.ns`, `'\x7f' (*\x7f*)`: DEL in a string and in a comment
  (`lex.string.single-quoted`, `lex.comment.block`).
- `text-157.ns`, `a\u{00a0}b`: a no-break space between identifiers,
  which is no whitespace, refused (`lex.source`, `lex.whitespace`).
- `text-158.ns`, `'\u{00a0}' (*\u{00a0}*)`: a no-break space in a string
  and in a comment (`lex.string.single-quoted`, `lex.comment.block`).
- `text-159.ns`, `!`: a binary selector of `!` alone
  (`lex.binary-selector`).
- `text-160.ns`, `x != y`: a binary selector beginning with `!` between
  identifiers (`lex.binary-selector`).
- `text-161.ns`, `#!=`: a symbol of a selector beginning with `!`
  (`lex.symbol`).
- `text-162.ns`, `!!x`: a selector of two `!` before an identifier
  (`lex.binary-selector`).
- `text-163.ns`, `(*\u{00a0}:t: x*)`: a no-break space before a
  comment's colon: no `lex.whitespace`, so no metadata comment
  (`lex.comment.metadata`).
- `text-164.ns`, `(*:t\u{00a0}u: x*)`: a no-break space inside a
  comment's tag: a tag's character, so a metadata comment
  (`lex.comment.metadata`).
- `text-165.ns`, `/// a \n  /// b\r\n/// c\rx /// d`: a block of `///`
  lines, indented, ended by a line feed, a carriage return and a line
  feed, and a carriage return, then a `///` after code: one comment a
  line (`lex.comment.line`).
- `text-166.ns`, `NewspeakNext\n1_000.000_1 1e1_0 1_6rF_F`: separators
  in a number's integer, fraction, exponent and radix digits, one number
  each (`lex.next.number.separator`).
- `text-167.ns`, `NewspeakNext\n1_foo 1_ 1._5`: a `_` no digit follows
  ends the number (`lex.next.number.separator`).
- `text-168.ns`, `NewspeakNext\na 1__0`: two separators in a row,
  refused at the number's first digit (`lex.next.number.separator`).
- `text-169.ns`, `NewspeakNext\n0x_FF`: a separator after a base
  prefix's letter, refused (`lex.next.number.separator`).
- `text-170.ns`, `NewspeakNext\n1_.5`: a separator before a point,
  refused (`lex.next.number.separator`).
- `text-171.ns`, `NewspeakNext\n-1__0`: a refused number's sign, the
  binary selector `-` before the refusal at the `1`
  (`lex.next.number.separator`, `lex.number.sign`).
- `text-172.ns`, `NewspeakNext\n-16rF__F`: no radix number after a sign,
  so `-`, the number `16` and an identifier, nothing refused
  (`lex.number.sign`).
- `text-173.ns`, `NewspeakNext\n0x1F 0o17 0b1010 -0x1F`: each base
  prefix, and one after a sign (`lex.next.number.prefix`).
- `text-174.ns`, `NewspeakNext\n0x 0b2 0xff 00x1`: a prefix no digit of
  its base follows, a lowercase hexadecimal digit and a prefix after
  `00`, each a number and an identifier (`lex.next.number.prefix`).
- `text-175.ns`, `NewspeakNext\n0x1F.5 0o78 0x1e2`: a prefixed number
  takes no fraction, no digit beyond its base and no exponent
  (`lex.next.number.prefix`).
- `text-176.ns`, `1_000 0x1F 1__0 0x_FF 1_.5`: in Newspeak3 numbers and
  identifiers, nothing refused (`lex.number`, `lex.identifier`).
- `text-177.ns`, `NewspeakNext\na 1.5e1__0`: a separator doubled in an
  exponent, refused at the number's first digit
  (`lex.next.number.separator`).
- `text-178.ns`, `NewspeakNext\na-1__0`: a `-` joined to an identifier
  before a refused number, the refusal at the `1`
  (`lex.next.number.separator`, `lex.number.sign`).
- `text-179.ns`, `NewspeakNext\na -0b_1`: a separator after a base
  prefix's letter behind a sign, refused at the `0`
  (`lex.next.number.separator`).
- `text-180.ns`, `NewspeakNext\n||| ||= |> ||> |||> >||`: runs of special
  characters holding bars, one binary selector each
  (`lex.next.binary-selector`).
- `text-181.ns`, `NewspeakNext\n| | || ||/// x\n{:x |-1}`: one bar and two
  bars alone, before a comment, and a bar before a signed number, the
  punctuation `|` and `||` (`lex.next.binary-selector`, `lex.number.sign`).
- `text-182.ns`, `NewspeakNext\nA <: B <-: c`: no mixin operator, `<:`
  read as `<` and `:`, and the eventual send operator kept
  (`lex.next.binary-selector`).
- `text-183.ns`, `NewspeakNext\nA <:= B`: `<` and a refused `:=`
  (`lex.next.binary-selector`, `lex.assignment-refused`).
- `text-184.ns`, `||| ||= |> | | || A <: B >||| {:x |-1}`: the same runs in
  Newspeak3, `||` read before a selector and `<:` the mixin operator
  (`lex.binary-selector`, `lex.punctuation`).
- `text-185.ns`,
  `NewspeakNext\n'\\n' "\\t" '\\0' '\\\\' 'it\\'s' "say \\"hi\\"" '\\u{41}' '\\u{1F600}' '\\u{1f600}' '"' "'" 'é𝔸' '' ""`:
  every escape in strings of either quote, a scalar value's escape in either
  case, the other quote unescaped and characters of two and four bytes: one
  string each (`lex.next.string`, `lex.next.string.escape`).
- `text-186.ns`,
  `NewspeakNext\n'\\u{D7FF}' '\\u{E000}' '\\u{10FFFF}' '\\u{0}' '\\u{00000a}'`:
  a scalar value's escape at the ends of the ranges it takes and of six digits:
  one string each (`lex.next.string.escape`).
- `text-187.ns`, `NewspeakNext\na '\\u{D800}'`: a surrogate's escape, refused at
  its `\\` (`lex.next.string.escape.invalid`).
- `text-188.ns`, `NewspeakNext\na '\\u{110000}'`: a code point past the last,
  refused at its `\\` (`lex.next.string.escape.invalid`).
- `text-189.ns`, `NewspeakNext\na '\\u{1234567}'`: seven digits, refused at the
  `\\` (`lex.next.string.escape.invalid`).
- `text-190.ns`, `NewspeakNext\na '\\q'`: an unknown escape, refused at its `\\`
  (`lex.next.string.escape.invalid`).
- `text-191.ns`, `NewspeakNext\na "b\\(c)"`: an interpolation, the head
  `"b\\(`, the identifier `c` and the tail `)"`
  (`lex.next.string.interpolation`).
- `text-192.ns`, `NewspeakNext\na '\\`: a `\\` the text ends after, refused at
  the `\\` before the string's own refusal (`lex.next.string.escape.invalid`).
- `text-193.ns`, `NewspeakNext\na 'b\r\nc`: a string broken by a carriage return
  and a line feed, refused at the carriage return (`lex.next.string.one-line`).
- `text-194.ns`, `NewspeakNext\na #"b\n`: a quoted symbol broken by a line feed,
  refused at it (`lex.next.string.one-line`, `lex.next.symbol.quoted`).
- `text-195.ns`, `NewspeakNext\na 'it\\'s`: a string the text ends in after an
  escaped quote, refused at its opening quote (`lex.next.string`).
- `text-196.ns`, `NewspeakNext\n'it''s' "a""b" """ x"`: no quote doubled: two
  strings each time, and `"""` before a space an opening no line break
  follows, refused at its first `"` (`lex.next.string`,
  `lex.next.string.multi-line`).
- `text-197.ns`, `NewspeakNext\n#'a b' #"a b" #'it\\'s' #"\\u{41}"`: quoted
  symbols of either quote with escapes, one symbol each
  (`lex.next.symbol.quoted`).
- `text-198.ns`, `NewspeakNext\na #'b`: a quoted symbol the text ends in,
  refused at its quote (`lex.next.string`, `lex.next.symbol.quoted`).
- `text-199.ns`, `'it''s' """ "a""b" '\\q' "\\"`: the same in Newspeak3: a
  doubled quote, the one-character string `"""`, a `\\` read as itself, nothing
  refused (`lex.string.single-quoted`, `lex.string.double-quoted`,
  `lex.string.one-character`).
- `text-200.ns`, `#"a b"`: a symbol of a double-quoted string in Newspeak3,
  refused at the `#` (`lex.symbol`).
- `text-201.ns`, `NewspeakNext\nx: """\n  a\n    b\n  """. y`: a multi-line
  string, one token from its opening `"""` to its closing one, between a
  keyword and a `.` (`lex.next.string.multi-line`).
- `text-202.ns`, `NewspeakNext\r\nx: """\r\n\ta\r\n\r\n\t"""\r\n`: the same with
  carriage returns and line feeds, an indentation of a tab and an empty
  line (`lex.next.string.line-ending`, `lex.next.string.indentation`).
- `text-203.ns`, `NewspeakNext\r"""\r  a\\\r  b\r  """`: carriage returns alone,
  and a continuation (`lex.next.string.line-ending`,
  `lex.next.string.continuation`).
- `text-204.ns`, `NewspeakNext\n"""abc"""`: an opening no line break follows,
  refused at its first `"` (`lex.next.string.multi-line`).
- `text-205.ns`, `NewspeakNext\na """\n  b`: a multi-line string the text ends
  in, refused at its opening (`lex.next.string.multi-line`).
- `text-206.ns`, `NewspeakNext\na """\n    a\n  b\n    """`: a line indented
  less than the closing line, refused at its start
  (`lex.next.string.indentation`).
- `text-207.ns`, `NewspeakNext\na """\n  b """ c`: a closing `"""` after other
  text on its line, refused where it stands (`lex.next.string.multi-line`).
- `text-208.ns`, `NewspeakNext\na #"""\n  b\n  """`: `#` before `"""`, refused
  at the `#` (`lex.symbol`, `lex.next.symbol.quoted`).
- `text-209.ns`, `NewspeakNext\n"""\n  " "" \\""" \\u{41}\n  """`: quotes and an
  escaped quote before two more inside a multi-line string, and an
  escape (`lex.next.string.multi-line`, `lex.next.string.escape`).
- `text-210.ns`, `NewspeakNext\n"""\n\ta\n  """`: a line indented by a tab
  where the closing line has spaces, refused at its start
  (`lex.next.string.indentation`).
- `text-211.ns`, `NewspeakNext\n"""\n b\n  \\q\n  """`: an unknown escape and a
  line indented less, the escape refused first, the indentation judged
  only once the closing line is read (`lex.next.string.escape.invalid`,
  `lex.next.string.indentation`).
- `text-212.ns`, `"""\n  a\n  """`: the same quotes in Newspeak3, two
  one-character strings `"""` around an identifier
  (`lex.string.one-character`).
- `text-213.ns`, `NewspeakNext\na """\n  b\\\n  """`: a continuation that ends the
  last line before the closing line, refused at its `\\`
  (`lex.next.string.continuation`).
- `text-214.ns`, `NewspeakNext\n"""\n  a\\ \t\n  b\n  """`: a continuation with a
  space and a tab between its `\\` and its line break
  (`lex.next.string.continuation`).
- `text-215.ns`, `NewspeakNext\na '\\ \nb'`: a `\\` before a space and a line
  break in a one-line string, refused at the `\\`
  (`lex.next.string.escape.invalid`).
- `text-216.ns`, `NewspeakNext\nr'C:\\temp' r"\\d+" r'\\' r'' r""`: raw strings
  of either quote, each `\\` its own, and the empty ones (`lex.next.string.raw`).
- `text-217.ns`, `NewspeakNext\nr#"say "hi""# r##"a"#b"## r#"a"##b`: raw strings
  whose `#`s let them hold a `"` that fewer `#` follow, and more `#` than the
  opening has read after the string as a symbol (`lex.next.string.raw`,
  `lex.symbol`).
- `text-218.ns`, `NewspeakNext\nr foo rx'a' r#foo r#'a' #r'a' 16r'a'`: an `r`
  that no raw string's opening follows directly, or that stands inside a token,
  is no prefix: identifiers, symbols and a string, and after a number the raw
  string `r'a'` (`lex.next.string.raw`, `lex.identifier`).
- `text-219.ns`, `r'a' r"a"`: the same spellings in Newspeak3, which has no raw
  string: the identifier `r` before each string (`lex.identifier`,
  `lex.string.single-quoted`, `lex.string.double-quoted`).
- `text-220.ns`, `NewspeakNext\na r#"b"`: a raw string the text ends in before
  its closing delimiter, refused at its `r` (`lex.next.string.raw`).
- `text-221.ns`, `NewspeakNext\na r'b\nc'`: a line break in a one-line raw
  string, refused where it stands (`lex.next.string.one-line`).
- `text-222.ns`, `NewspeakNext\nr"""\n  C:\\temp\\\n    \\n "q"\n\n  """`: a
  multi-line raw string, its `\\`s standing as they are, a blank line among its
  lines (`lex.next.string.raw.multi-line`).
- `text-223.ns`, `NewspeakNext\na r#"""\n    a\n  b\n    """#`: a multi-line raw
  string with a line indented less than its closing line, refused at its start
  (`lex.next.string.indentation`).
- `text-224.ns`, `NewspeakNext\na r"""\n  b """ c`: a multi-line raw string's
  closing delimiter after other text on its line, refused where it stands
  (`lex.next.string.raw.multi-line`).
- `text-225.ns`, `NewspeakNext\na r#"""#x`: the opening of a multi-line raw
  string that no line break follows, refused at its `r`
  (`lex.next.string.raw.multi-line`).
- `text-226.ns`, `NewspeakNext\nr#"""\r\n  a """ b\r\n  """#`: a multi-line raw
  string with `#`s and carriage returns and line feeds, a `"""` that no `#`
  follows standing in a line (`lex.next.string.raw.multi-line`,
  `lex.next.string.line-ending`).
- `text-227.ns`, `NewspeakNext\nx: 'a \\(b) c \\((d + e) * f) g'.`: a head, a
  middle and a tail, the parentheses inside the second interpolation counted
  (`lex.next.string.interpolation`).
- `text-228.ns`, `NewspeakNext\n"a\\("b\\(c)d")e"`: an interpolated string
  inside an interpolation, each `)` closing the innermost
  (`lex.next.string.interpolation`).
- `text-229.ns`, `NewspeakNext\n"""\n  a \\(x) b\n  c \\(\ny) d\n  """`: a
  multi-line string's interpolations, the line `y) d` beginning inside one
  and not judged by the indentation (`lex.next.string.interpolation`,
  `lex.next.string.indentation`).
- `text-230.ns`, `NewspeakNext\n"""\n  a \\(x)\n b\n  """`: a line of the
  text after an interpolation indented less than the closing line, refused
  at its start, before the tokens read after it
  (`lex.next.string.indentation`).
- `text-231.ns`, `NewspeakNext\na '\\(b (c)`: an interpolation the text ends
  in, refused at its string's quote (`lex.next.string.interpolation`).
- `text-232.ns`, `NewspeakNext\n'\\("\\(x`: two interpolations the text ends
  in, refused once, at the innermost string's head
  (`lex.next.string.interpolation`).
- `text-233.ns`, `NewspeakNext\na '\\(b)c`: a string the text ends in after an
  interpolation, refused at its opening quote (`lex.next.string`).
- `text-234.ns`, `NewspeakNext\n'\\(b)\nc'`: a line break in a one-line
  string's text after an interpolation, refused where it stands
  (`lex.next.string.one-line`).
- `text-235.ns`, `NewspeakNext\nr'\\(x)' #'a\\(b)'`: a raw string, which
  holds no interpolation, and a quoted symbol, whose `\\(` is refused as an
  unknown escape (`lex.next.string.raw`,
  `lex.next.string.escape.invalid`).
- `text-236.ns`, `NewspeakNext\n'\\(x (* ( *) /// )\n)'`: a comment's
  parentheses and a line comment inside a one-line string's interpolation,
  none of them counted, and the line break the line comment ends in
  refused where it stands (`lex.next.string.interpolation`,
  `lex.next.string.one-line`).
- `text-237.ns`, `'\\(x)'`: the same characters in Newspeak3, one string
  (`lex.string.single-quoted`).
- `text-238.ns`, `NewspeakNext\n"""\n  \\(x)"""`: a closing `"""` after an
  interpolation on its line, refused where it stands
  (`lex.next.string.multi-line`).
- `text-239.ns`, `NewspeakNext\n'a\\(x)\\q'`: an unknown escape in a string's
  tail, refused at its `\\` (`lex.next.string.escape.invalid`).
- `text-240.ns`, `NewspeakNext\n"""\n  a\\(x)\\\n  """`: a continuation in a
  tail before the closing line, refused at its `\\`
  (`lex.next.string.continuation`).
- `text-241.ns`, `NewspeakNext\nx: 'a\\(\n  b)c'.`: a line break in a one-line
  string's interpolation, refused where it stands
  (`lex.next.string.one-line`).
- `text-242.ns`, `NewspeakNext\n'a\\("""\n  b\n  """)'`: a multi-line string
  inside a one-line string's interpolation, refused at the line break its
  opening needs (`lex.next.string.one-line`).
- `text-243.ns`, `NewspeakNext\n"""\n  \\('\\(\nx)')\n  """`: a line break in a
  one-line string's interpolation inside a multi-line string's
  interpolation, refused where it stands (`lex.next.string.one-line`).
- `text-244.ns`, `NewspeakNext\n'a\\(x (* \r\n *))b' 'c\\(d (* e *) )f'`: a block
  comment holding a carriage return and a line feed inside a one-line
  string's interpolation, refused at the carriage return, and one on its
  line, which stands (`lex.next.string.one-line`).
- `text-245.ns`, `(* c *) /// d\nNewspeakNext 1_0 0x1F`: the language id
  after a block and a line comment, so NewspeakNext's numbers
  (`lex.next.dialect`, `lex.next.number.separator`,
  `lex.next.number.prefix`).
- `text-246.ns`, `NewspeakNextX 1_0 0x1F`: another identifier first, so
  Newspeak3's numbers and identifiers (`lex.next.dialect`).
- `text-247.ns`, `NewspeakNext: 1_0 0x1F`: a keyword first, so Newspeak3
  (`lex.next.dialect`).
- `text-248.ns`, `'Cat' NewspeakNext 1_0 0x1F`: a string first, so
  Newspeak3 (`lex.next.dialect`).
- `text-249.ns`, `'a\\nb' 'a\nb'`: in Newspeak3 a `\\` read as itself and
  a line feed inside a string, one string each
  (`lex.string.single-quoted`).
- `text-250.ns`, `NewspeakNext\n'a\\nb' 'c\\(d (* e *))f' r'g' #'h'`: the
  same escape in NewspeakNext, a line feed's, and one-line literals whose
  interpolation holds a comment on its line (`lex.next.string.escape`,
  `lex.next.string.one-line`).
- `text-251.ns`, `NewspeakNext\na 'a\nb'`: a line feed in a string,
  refused where it stands (`lex.next.string.one-line`).
- `text-252.ns`, `NewspeakNext\nreturn ^1`: a `^` in NewspeakNext code,
  refused where it stands (`lex.next.caret-refused`).
- `text-253.ns`, `NewspeakNext\n'a^b' (* ^ *) r'^' return 1`: a `^` in a
  string, a comment and a raw string, read with them
  (`lex.next.caret-refused`).
