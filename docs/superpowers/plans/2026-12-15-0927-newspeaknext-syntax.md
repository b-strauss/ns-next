# NewspeakNext's own syntax — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A module headed `NewspeakNext` is read, formatted, analyzed, debugged, run and converted by NewspeakNext's own lexical structure and grammar as issue 421 decides them -- in `ns-syntax`, the runtime, the analyzer, the plugin and the formal model, proved and held to each other by the differential runs -- while every Newspeak3 module reads, prints and runs exactly as before.

**Architecture:** The dialect is read before lexing from the module's first token (`lexer::dialect_of`), so the lexer and the parser each branch on one field where NewspeakNext's rules differ; the AST stays one AST for both dialects, gaining only the nodes NewspeakNext alone writes (an interpolation, a parenthesized superclass receiver, an object literal's word), so the resolver, the compiler, the debugger and the analyzer see the same trees. The formal model already carries the dialect through its grammar; its lexical structure takes it too, and every grammar change lands in the Rust parser and the model in the same task, so the grammar's differential run stays green at every commit. The printer prints each dialect; the converter is a tree pass plus the other dialect's printer.

**Tech Stack:** Rust (`ns-syntax`, `ns-runtime`, `ns-analyzer`, `ns-cli`, `xtask`), Kotlin (the plugin), Lean 4 (`formal-model/`), Newspeak (`Kernel.ns`, goldens), mdBook (`docs/spec/`).

**Spec:** `docs/issues/0421-newspeaknext-has-no-syntax-of-its-own.md` (the decisions of 2026-12-14 and 2026-12-15 under "Options", the conditions under "What decides it"), `docs/issues/0430-a-superclass-clause-cannot-take-a-parenthesized-receiver.md` (Task 20), `docs/references/newspeak-spec.md` §2.2.3, §5.1, §6.1-§6.3.

## Global Constraints

- Branch `feature/newspeaknext-syntax`; every commit is work in progress until the pull request's checks pass; nothing is pushed by a subagent. Commits are conventional and end with the committing model's `Co-Authored-By` trailer.
- **The class body is laid out in three braced groups**, the instance side's header group, its members and the class side: `class A x: a extends S new: a { | slots | initializer statements } { members } : { class-side members }`. The user decided (2026-12-15) that everything is built regardless of the open layout question (2b); a later decision of 2b changes `syntax.next.class-body` and the printer's arm for it, nothing else.
- Every Newspeak3 text lexes, parses, prints and runs exactly as at the branch's start: no Newspeak3 rule, token kind, AST shape, diagnostic or printed layout changes. The existing suites, goldens, differential runs and the plugin's comparison are the proof and stay green unchanged.
- Both dialects stay for good (issue 421): the runtime, the analyzer and the plugin read Newspeak3 and NewspeakNext alike; NewspeakNext is no migration target.
- The dialect is decided before the first token: `NewspeakNext` exactly, as the first token after whitespace and comments, selects NewspeakNext; anything else selects Newspeak3, as `Parser::parse_module` decides `Module::dialect` (`crates/ns-syntax/src/parser/declaration.rs:887-916`). A test holds the two decisions together.
- Same semantics: a NewspeakNext module means what its Newspeak3 conversion means. The one exception is the parenthesized superclass receiver (SR1), which has no Newspeak3 form.
- Lexical values, exactly: escapes `\n \t \r \0 \\ \' \"` and `\u{H…}` of 1 to 6 hexadecimal digits naming a Unicode scalar value (at most `10FFFF`, not `D800`–`DFFF`); any other `\` sequence in a non-raw string is refused. `_` stands only between two digits of one number (a radix number's extended digits count), exactly one: `1__0`, `0x_FF`, `1_.5` refused; a `_` not followed by a digit ends the number, `1_foo` is `1` and `_foo`. `0x`, `0o`, `0b` take an integer only and are taken only when a digit of their base follows (`0x` alone is `0` and `x`); sign `-0x1F`. A `"""` string: `"""`, a line break, the lines, the closing `"""` on a line of its own whose leading whitespace is taken from every line, a line indented less refused (blank lines excepted), the first and last line break not its own, every line break `\n`, escapes applying, `\` before a line break joining the lines. Raw strings `r'…'`, `r"…"`, `r#"…"#` (any number of `#`), `r"""…"""`, `r#"""…"""#`, `\` meaning nothing, the indentation rule applying to the multi-line forms. Interpolation `\(` … `)` in `'…'`, `"…"` and `"""…"""`, never in a raw string or a symbol, meaning `'head' , expression asString , …`. A quoted symbol is `#` and a one-line non-raw string of either quote, its escapes applying, an interpolation refused.
- Grammar values, exactly: no `=` before a method's body or in the class header, `=` staying in slots; `extends` before the superclass clause, `with` before each mixin level; closures `{:x | x}`, tuples `[1. 2]`, parentheses for expressions alone; `[` directly after a name or a selector opens type arguments, anywhere else a tuple; `<T>` with every closing `>` a token of its own (`<Integer>=`, `<T>|`, `<x: <y: 1>>` refused); a tuple type `<[A. B]>`, a block type `<{:A | R}>`; the bound `satisfies`, contextual, in type parameters `[K satisfies Comparable, V]` and where clauses; no `<:`; a delimiter `|` is the token `|` alone (`{:x | | t | t}`), a simultaneous section `|| a = 1. b = 2 ||`, `| | a | |` refused; `class`, `public`, `protected`, `private`, `lazy`, `extends`, `with`, `satisfies`, `object` contextual, decided by two tokens at a member's start (`class {` a method, `class Inner` a class), the class header (`extends {` a factory message, `extends S` a superclass clause), the superclass clause (`with M` a mixin, `with {` a unary message) and an expression's start (`object {`, `object extends` an object literal); reserved words refused by the tree as in Newspeak3 (`r[syntax.reserved-word]`); a parenthesized superclass receiver `class W extends (platform ui) Panel { … }`; pattern literals `<x: 1>`, nested ones closed `> >`.
- An object literal (`object { … }`, `object extends P with M { … }`) is parsed in NewspeakNext and refused under the gap `r[syntax.gap.object-literal]` as Newspeak3 refuses its form: its semantics is issue 134's, in both dialects. A scaled decimal `2.50s` stays issue 139's in both dialects. No map literal (issue 429).
- The converter: `ns-next-analyzer fmt --to NewspeakNext|Newspeak3 [--check] <paths>`, both ways, refusing with rule and place what has no form in the other dialect; strings to NewspeakNext readably per issue 421 (unchanged where possible; a doubled quote through the other quote where it is absent, else `\'`; a backslash makes it raw, `r'…'`/`r"…"`/`r#"…"#`; several lines `"""`, or `r"""…"""` with a backslash); to Newspeak3 an escape becomes its character, and a string holding a code point that is neither visible nor a space, a tab or a line feed is refused (CVE-2021-42574).
- `Object>>asString` answers `printString`; the classes that answer their own keep theirs.
- No new rule changes a Newspeak3 rule. New rules are NewspeakNext's: `lex.next.<topic>` in a section "NewspeakNext" of `lexical-structure.md`, `syntax.next.<topic>` in a section "NewspeakNext" of `grammar.md`, generated from the model where the chapter's productions are; `semantics.interpolation` and the superclass receiver's rules in `semantics.md`. Every test names its rules.
- No recursion per nesting level the input controls (an interpolation inside an interpolation, a brace inside a brace beyond the parser's existing nesting limit, `r[syntax.nesting-limit]`): an explicit stack in the lexers, the existing nesting count in the parser, and the model's compiled lexer a loop.
- A change to `crates/ns-syntax/src/lexer.rs` is mirrored in `editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/lexer/NewspeakLexer.kt` in the same commit.
- Names are written out (`CLAUDE.md`), in Rust, Kotlin and Lean.
- Gates per `CLAUDE.md`: `cargo xtask gates commit` at every commit changing more than Markdown; `lean` at every commit touching `crates/ns-syntax`, `docs/spec/`, `formal-model/`, the dumps or the plugin's lexer; `analyzer` where `crates/ns-analyzer` changes. A differential run's disagreement is fixed, never listed as expected (`formal-model.md`, decision 17). A new golden's `.toml` is recorded with `NS_NEXT_NO_JIT=1` and its output checked by hand against the rules first.
- Ordering: the lexical rules land in Rust (Tasks 1-8) before the model has them (Task 9), so no NewspeakNext source the differential runs read uses a `lex.next.*` rule before Task 10. Every grammar task (11-17) changes the Rust parser, the dump, the printer, the model, the book and the golden `goldens/language/syntax/dialect_newspeak_next.ns` together, so the grammar's differential run and the formatting gate stay green at its end.

## Review Focus

1. An interpolation nested 10,000 deep, a brace nesting at `r[syntax.nesting-limit]` and one past it, and a `"""` string of a mebibyte: lexed and parsed by Rust, Kotlin and the compiled model without stack exhaustion, in linear time -- Task 10's and Task 17's long inputs.
2. A NewspeakNext file checked out with CRLF: a `"""` string's value holds `\n` only; an ordinary string with a CR before its line feed is refused at the break as with LF -- Task 6.
3. Every golden and every corpus module converted to NewspeakNext and back: the abstract syntax unchanged, and every converted golden running to its recorded outcome -- Task 23.
4. The editor typing a NewspeakNext module half-written -- an unclosed `{`, a header with `extends` and nothing after, an unterminated interpolation -- answers a recovered module that keeps decision 16's two properties, and the plugin's lexer restarts without looping -- Tasks 8, 17, 25.
5. The same text under both headers -- `1_000`, `0x1F`, `r'a'`, `|||`, `'a\nb'`, `'it''s'`, `[1. 2]`, `{1. 2}`, `foo = ( )` -- read by each dialect as its rules say -- the dialect-pair tests every task extends.

---

## Part A: the lexical structure

### Task 1: The dialect before the first token

**Files:**
- Modify: `crates/ns-syntax/src/lexer.rs` (constructor, `dialect` field, `dialect_of`), `crates/ns-syntax/src/lib.rs` (`lex`, `parse`, `parse_for_editor`, `parse_code_body`), every other caller of `Lexer::new` (`grep -rn "Lexer::new" crates`)
- Modify: `crates/ns-analyzer/src/token_dump.rs` (dump the dialect), `formal-model/Differential/Lexer.lean` (read the field and ignore it until Task 9)
- Modify: `NewspeakLexer.kt` (`start` reads the dialect from the buffer's offset 0)
- Modify: `docs/spec/language/lexical-structure.md` (section "NewspeakNext", `lex.next.dialect`)
- Test: `crates/ns-syntax/tests/dialects.rs`

**Interfaces:**
- Produces: `pub fn dialect_of(source: &str) -> Dialect` in `ns_syntax::lexer`; `Lexer::new(source: &str, dialect: Dialect) -> Lexer`; the token dump's object gains `"dialect": "Newspeak3" | "NewspeakNext"`; in `tests/dialects.rs` the helper `fn kinds_in(dialect: Dialect, source: &str) -> Vec<(TokenKind, &str)>`, which later tasks use.

- [ ] **Step 1: Write the failing tests** `the_dialect_is_read_from_the_first_token` (`NewspeakNext class A = ()()` → NewspeakNext; `Newspeak3 …`, `class A …`, `'Cat' class A …` → Newspeak3; `(* c *) /// d\nNewspeakNext class …` → NewspeakNext; `NewspeakNextX class …` → Newspeak3) and `the_lexer_and_the_parser_decide_the_same_dialect` (those sources and every `.ns` under `goldens/`: `dialect_of(source) == parse_for_editor(source).dialect`). `// spec: lex.next.dialect`, `// spec: syntax.language-id`.
- [ ] **Step 2: Run** `cargo nextest run -p ns-syntax --test dialects` — FAIL, `dialect_of` not found.
- [ ] **Step 3: Implement** `dialect_of` by the existing `skip_trivia` and one identifier; thread the dialect through every caller (`parse_code_body` already has one). The lexer does nothing else with it yet.
- [ ] **Step 4: Mirror** in `NewspeakLexer.kt`; write `lex.next.dialect` and the section's opening (NewspeakNext's lexical structure is Newspeak3's but where a `lex.next.*` rule says otherwise).
- [ ] **Step 5: Run** `cargo xtask gates commit lean analyzer` — PASS.
- [ ] **Step 6: Commit** `feat(syntax): read a module's dialect before its first token`.

### Task 2: Numbers

**Files:**
- Modify: `crates/ns-syntax/src/lexer.rs`, `NewspeakLexer.kt`, `crates/ns-runtime/src/number_literal.rs` (`read_number_literal` reads `_` and the prefixes; no Newspeak3 token holds either)
- Modify: `lexical-structure.md` (`lex.next.number.separator`, `lex.next.number.prefix`)
- Test: `crates/ns-syntax/tests/dialects.rs`, `crates/ns-syntax/tests/lexer_refusals.rs`, `number_literal.rs`'s tests

**Interfaces:**
- Produces: one `TokenKind::Number` for `1_000`, `16rFF_FF`, `0x1F`, `-0x1F`; `read_number_literal("0xFF_FF")` → `NumberLiteral::Integer` of 65535.

- [ ] **Step 1: Write the failing tests** `a_digit_separator_is_part_of_a_newspeaknext_number` (`1_000`, `16rFF_FF`, `0xFF_FF`, `1_000.000_1`, `1e1_0` one Number each; `1_foo` → `1`, `_foo`; `1__0`, `0x_FF`, `1_.5` refused under `lex.next.number.separator`), `a_base_prefix_takes_an_integer` (`0x1F`, `0o17`, `0b1010`, `-0x1F`; `0x` → `0`, `x`; `0b2` → `0`, `b2`), `numbers_read_by_each_dialect` (`1_000`, `0x1F` under both headers); in `number_literal.rs` `separated_and_prefixed_integers_have_their_values` (`1_000` → 1000, `0xFF_FF` → 65535, `-0x1F` → -31, `0b1010` → 10, `1_000.5` → 1000.5).
- [ ] **Step 2: Run** them — FAIL.
- [ ] **Step 3: Implement**, branching on the dialect at the separator and the prefix only; mirror; write the rules.
- [ ] **Step 4: Run** the tests and `cargo xtask gates commit lean` — PASS.
- [ ] **Step 5: Commit** `feat(syntax): NewspeakNext's digit separators and base prefixes`.

### Task 3: The bar by maximal munch

**Files:**
- Modify: `crates/ns-syntax/src/lexer.rs`, `NewspeakLexer.kt`, `lexical-structure.md` (`lex.next.binary-selector`)
- Test: `crates/ns-syntax/tests/dialects.rs`

**Interfaces:**
- Produces: in NewspeakNext a run of special characters is one token, `|` included: exactly `|` is `Bar`, exactly `||` `DoubleBar`, any longer run `BinarySelector`; `<:` is `LessThan`, `Colon` (no `MixinOperator`).

- [ ] **Step 1: Write the failing test** `the_bar_is_read_by_maximal_munch_in_newspeaknext` (`|||`, `||=`, `|>` one BinarySelector each; `| |` two Bars; `||` DoubleBar; `{:x |-1}` Bar, Number `-1`; `<:` LessThan, Colon; the same texts under Newspeak3 as today).
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement**, mirror, write the rule. **Step 4: Run** it and `cargo xtask gates commit lean` — PASS.
- [ ] **Step 5: Commit** `feat(syntax): NewspeakNext reads the bar by maximal munch`.

### Task 4: One place for literal values

**Files:**
- Create: `crates/ns-syntax/src/literal_values.rs`
- Modify: `crates/ns-syntax/src/parser/expression.rs` (`unescape_string`, line 1060), `crates/ns-syntax/src/parser/declaration.rs` (`string_lexeme_body`, line 2140), their callers, `lib.rs`

**Interfaces:**
- Produces: `pub fn string_value(text: &str, dialect: Dialect) -> String`, `pub fn symbol_value(text: &str, dialect: Dialect) -> String` over a token's spelling the lexer accepted; the Newspeak3 arms are today's two functions, which they replace. No behaviour changes.

- [ ] **Step 1: Write** `newspeak3_values_are_unchanged` over `'it''s'`, `"a"`, `"""`, `'a\nb'` (four characters), `#'a b'`, `#'it''s'`, against today's functions before their removal.
- [ ] **Step 2: Implement**; the parser passes its dialect.
- [ ] **Step 3: Run** `cargo xtask gates commit lean` — PASS.
- [ ] **Step 4: Commit** `refactor(syntax): decode string and symbol values in one place, by dialect`.

### Task 5: Ordinary strings and quoted symbols

**Files:**
- Modify: `lexer.rs`, `literal_values.rs`, `NewspeakLexer.kt`, `lexical-structure.md` (`lex.next.string`, `lex.next.string.escape`, `lex.next.string.escape.invalid`, `lex.next.string.one-line`, `lex.next.symbol.quoted`)
- Test: `tests/dialects.rs`, `tests/lexer_refusals.rs`, `literal_values.rs`

**Interfaces:**
- Consumes: Task 4. Produces: NewspeakNext's arms of `string_value` and `symbol_value` for one-line strings; a quote is never doubled (`'it''s'` is two strings).

- [ ] **Step 1: Write the failing tests** `escapes_have_their_values` (`'\n'`, `"\t"`, `'\0'`, `'\\'`, `'it\'s'`, `"say \"hi\""`, `'\u{41}'` → `A`, `'\u{1F600}'`), `the_boundary_code_points` (`\u{D7FF}`, `\u{E000}`, `\u{10FFFF}` accepted; `\u{D800}`, `\u{DFFF}`, `\u{110000}`, `\u{}`, `\u{1234567}`, `\u41` refused under `lex.next.string.escape.invalid`), `an_unknown_escape_is_refused` (`'\q'`, `'\x41'`), `a_line_break_ends_an_ordinary_string_with_a_refusal` (LF and CRLF, at the break), `a_doubled_quote_is_two_strings_in_newspeaknext`, `a_quoted_symbol_takes_the_escapes` (`#'a b'`, `#"a b"`, `#'it\'s'` → `it's`).
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement**, mirror, write the rules. **Step 4: Run** and `cargo xtask gates commit lean` — PASS.
- [ ] **Step 5: Commit** `feat(syntax): NewspeakNext's strings with backslash escapes`.

### Task 6: `"""` strings

**Files:**
- Modify: `lexer.rs`, `literal_values.rs`, `NewspeakLexer.kt`, `lexical-structure.md` (`lex.next.string.multi-line`, `lex.next.string.indentation`, `lex.next.string.line-ending`, `lex.next.string.continuation`)
- Test: `tests/dialects.rs`, `tests/lexer_refusals.rs`, `literal_values.rs`

- [ ] **Step 1: Write the failing tests** `a_multi_line_string_takes_the_closing_indentation` (closing at 4, lines at 4 and 6 → 0 and 2), `a_line_indented_less_is_refused` (at that line), `a_blank_line_needs_no_indentation`, `every_line_break_is_a_line_feed` (LF and CRLF give equal values), `a_backslash_before_a_line_break_joins_the_lines`, `the_opening_needs_a_line_break` (`"""abc"""` refused), `an_unterminated_multi_line_string_is_refused_at_its_opening`, `quotes_stand_freely_inside` (`"`, `""`, `\"""`).
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement**, checking the indentation in the one scan; mirror (one token across lines, restart points at token boundaries); write the rules. **Step 4: Run** and `cargo xtask gates commit lean` — PASS.
- [ ] **Step 5: Commit** `feat(syntax): NewspeakNext's multi-line strings`.

### Task 7: Raw strings

**Files:**
- Modify: `lexer.rs` (an `r` directly before `'`, `"` or `#`), `literal_values.rs`, `NewspeakLexer.kt`, `lexical-structure.md` (`lex.next.string.raw`)
- Test: `tests/dialects.rs`, `tests/lexer_refusals.rs`, `literal_values.rs`

- [ ] **Step 1: Write the failing tests** `a_raw_string_keeps_its_backslashes` (`r'C:\temp'`, `r"\d+\.\d+"`, `r'\(x)'`), `hashes_let_a_raw_string_hold_its_quote` (`r#"say "hi""#`, `r##"a"#b"##`), `a_raw_multi_line_string_takes_the_indentation_rule`, `an_unterminated_raw_string_is_refused_at_its_opening`, `r_alone_stays_an_identifier` (`r`, `r foo`, `rx'a'` → `rx`, String), `16r'a'` → Number, String; `r'a'` under Newspeak3 → Identifier, String.
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement**, mirror, write the rule. **Step 4: Run** and `cargo xtask gates commit lean` — PASS.
- [ ] **Step 5: Commit** `feat(syntax): NewspeakNext's raw strings`.

### Task 8: The tokens of an interpolation

**Files:**
- Modify: `crates/ns-syntax/src/token.rs`, `lexer.rs` (a stack of open interpolations), `crates/ns-syntax/src/parser/expression.rs` (refuse the tokens until Task 16), `NewspeakLexer.kt`, `NewspeakTokenTypes.kt`, `NewspeakHighlightingLexer.kt`, `crates/ns-analyzer/src/semantic_tokens.rs` where it matches token kinds
- Modify: `lexical-structure.md` (`lex.next.string.interpolation`), `grammar.md` (gap `syntax.gap.interpolation`, removed by Task 16)
- Test: `tests/dialects.rs`, `tests/parser_refusals.rs`

**Interfaces:**
- Produces: `TokenKind::StringHead` (the opening quote through `\(`), `TokenKind::StringMiddle` (the closing `)` through the next `\(`), `TokenKind::StringTail` (the closing `)` through the closing quote), the expression's own tokens between them, a `(` inside counted so that only its match closes it; in the plugin a lexer state that is 0 at every boundary outside an interpolation and encodes the stack otherwise, so IntelliJ restarts only at 0.

- [ ] **Step 1: Write the failing tests** `an_interpolation_is_a_head_its_tokens_and_a_tail` (`"x = \(x)!"`), `parentheses_inside_an_interpolation_are_counted` (`"\((a + b) * c)"`), `interpolations_nest` (`"a\("b\(c)d")e"`), `two_interpolations_have_a_middle`, `raw_strings_and_symbols_do_not_interpolate`, `an_unterminated_interpolation_is_refused_at_its_head`; in `parser_refusals.rs` `an_interpolation_is_refused_until_the_grammar_takes_it`.
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement** with a `Vec` of open interpolations (quote form, parenthesis depth); mirror with the state; colour the kinds as strings. **Step 4: Run** and `cargo xtask gates commit lean analyzer` — PASS.
- [ ] **Step 5: Commit** `feat(syntax): the tokens of a NewspeakNext interpolation`.

### Task 9: The model's lexical structure takes the dialect

**Files:**
- Create: `formal-model/FormalModel/Dialect.lean` (`Dialect`, `dialectOfLanguageId`, moved from `Grammar/Syntax.lean`)
- Modify: every module under `formal-model/FormalModel/Lexical/`, `Grammar/Alphabet.lean` (`tokensOf` over the new kinds), `Grammar/Composition.lean`, `FormalModel.lean`, `Differential/Lexer.lean`, `Differential/GenerateLexical.lean` (`--dialect`)
- Modify: `docs/design/formal-model.md` ("The lexical model"; decision 33 rewritten in the present tense: the dialects' lexical structures differ and the model takes the dialect)

**Interfaces:**
- Produces: `Segments (dialect : Dialect) (text : String) …`, `lex (dialect : Dialect) (text : String)`, `dialectOfText (text : String) : Dialect` with `dialectOfText_agrees` (equal to the parsed module's `dialectOfLanguageId` wherever it parses); `lex_sound`, `lex_complete`, `segmentation_exists_unique`, `projectToRust`'s theorems, `lexReading_refused`, `lex_print_arranged`, `ProductionsEquivalence`'s theorems for every dialect; `parseText` lexing in `dialectOfText text`, `parseText_spec` restated; token kinds `stringHead`, `stringMiddle`, `stringTail`; `production` with the `lex.next.*` productions.

- [ ] **Step 1: Parameterize** every definition and theorem with NewspeakNext's arm equal to Newspeak3's; `lake build`, `lake exe check-axioms`, `cargo xtask gates lean` — PASS. Commit `refactor(formal-model): the lexical structure takes the dialect`.
- [ ] **Step 2: Numbers and the bar** (Tasks 2-3) with their productions, equivalences and an example theorem per Rust test (`-- spec: lex.next.…`). Commit `feat(formal-model): NewspeakNext's numbers and bar`.
- [ ] **Step 3: Strings** (Tasks 5-7), the indentation rule a declarative relation over the lines. Commit `feat(formal-model): NewspeakNext's strings`.
- [ ] **Step 4: Interpolation** (Task 8), nesting a recursive clause as `CommentItems`, the compiled `lex` a loop over an explicit stack. Commit `feat(formal-model): the tokens of an interpolation`.
- [ ] **Step 5:** after each step `cargo xtask gates lean` — PASS; `cargo xtask grammar-blocks` writes the `lex.next.*` productions into `lexical-structure.md`.

### Task 10: The lexical structure in the differential runs

**Files:**
- Create: `formal-model/fixtures/lexical/newspeaknext/` (a refusal under every `lex.next.*` rule, the near ties of Tasks 2-8, the dialect pairs)
- Modify: `xtask/src/lexer_differential.rs`, `xtask/src/generated_texts.rs` (NewspeakNext's texts, the header first; `NS_NEXT_LEXICAL_SEED` repeats both), `xtask/src/long_inputs.rs` (Review Focus 1's interpolation and `"""` string), the plugin's `LexerComparisonTest`
- Modify: `docs/design/editor-support.md` (the plugin's lexer reads both dialects; its state)

- [ ] **Step 1: Write** the fixtures and teach the runs NewspeakNext.
- [ ] **Step 2: Run** `cargo xtask gates commit lean` — PASS; a disagreement fixed where the rule is broken.
- [ ] **Step 3: Commit** `test: NewspeakNext's lexical structure in the differential runs`.

## Part B: the grammar

Each task below changes, together: the parser (`crates/ns-syntax/src/parser/`, a dialect branch where the production differs), the AST where a node is new, `attach.rs` for its comments, the recovery of `parse_for_editor` (decision 16's two properties), `crates/ns-analyzer/src/syntax_dump.rs` and the model's `FromJson`/`ToJson`, the printer's NewspeakNext arm (`crates/ns-syntax/src/printer/`), the model's grammar (`Derives` constructors for `.newspeakNext`, `Valid`'s conditions, `grammarTable`, `Lookaheads.lean`'s predicates, `abstractOf`, the theorems `parse_sound`, `parse_complete`, `valid_unique`, `labels_change_no_derivation`, `parse_refusal_sound`, `parseText_print`, and the modules they rest on), the generator's NewspeakNext arm, the book (`syntax.next.*` rules in `grammar.md`'s section "NewspeakNext", the blocks written by `cargo xtask grammar-blocks`), `formal-model/fixtures/syntax/` (a refusal under every new rule, a code body and a module per construct), the golden `goldens/language/syntax/dialect_newspeak_next.ns` rewritten into what NewspeakNext reads so far (its `.toml` unchanged: the program means the same), and `docs/design/formatting.md`'s NewspeakNext layout. Each task's tests: in `crates/ns-syntax/tests/dialects.rs` a `parses_like_newspeak3` assertion per construct (the NewspeakNext text and its Newspeak3 counterpart give equal trees but for the dialect and spans, through a helper `fn same_tree(next: &str, newspeak3: &str)`), a refusal test per rule in `tests/parser_refusals.rs`, a printer round trip `print(parse(text)) == text` in `tests/format_rules.rs`, and the model's example theorems. Its end: `cargo xtask gates commit lean analyzer` — PASS, one commit `feat(syntax): …` or several, each green.

### Task 11: Braces and brackets

- Class bodies, the class side and method bodies in `{}` (three groups, Global Constraints); closures `{:x | x}`, `{}` the empty closure; tuples `[1. 2]`, `[]`; parentheses for expressions alone; `[` after a name or a selector opens type arguments, elsewhere a tuple. No `=` before a method's body.
- Rules: `syntax.next.class-body`, `syntax.next.method`, `syntax.next.block`, `syntax.next.tuple`, `syntax.next.type-arguments`.
- Tests: `same_tree` for `foo { ^1 }` / `foo = ( ^1 )`, `at: i put: v { }`, `{:x | x}` / `[:x | x]`, `[1. 2]` / `{1. 2}`, `List[E] new` / `List[E] new`; refusals: `foo = { }`, `{1. 2}` as a tuple, `( | t | )` as a body.
- [ ] Steps: failing tests; parser and AST; dump and model `FromJson`; printer; model grammar and theorems; book; fixtures; golden; gates; commit `feat(syntax): NewspeakNext's braces and brackets`.

### Task 12: The class header

- No `=`; `extends` and the superclass clause; `with` before each mixin level; a factory message after the name (`class A x: a extends …`); `class B extends S with M.` for a mixin application without body.
- Rules: `syntax.next.class-declaration`, `syntax.next.inheritance-clause`, `syntax.next.mixin-application`.
- Tests: `same_tree` for `class A x: a extends S new: a with M1 m: a with M2 n: a { } { }` / `class A x: a = S new: a <: M1 m: a <: M2 n: a ( ) ( )`, `class B extends S with M.` / `class B = S <: M.`; a header without `extends` (`class A { } { }`, superclass `Object`, as Newspeak3's `class A = ( ) ( )`); refusals: `class A = S { }`, `class A extends S <: M { }`.
- [ ] Steps as Task 11; commit `feat(syntax): NewspeakNext's class header`.

### Task 13: The contextual words by two tokens

- `class`, `public`, `protected`, `private`, `lazy`, `extends`, `with`, `object` at the four places of the Global Constraints; reserved words refused by the tree (`r[syntax.reserved-word]`, unchanged).
- The model: every error label of the new productions proved safe with the two-token predicates (`Lookaheads.lean`, `Admissible.lean`). **If a label cannot be proved safe, stop and put it to the user** with the production and the counterexample: the decision R3 rested on that being so.
- Rules: `syntax.next.unreserved-word`.
- Tests: a method `class { }` and a class `class Inner { } { }` side by side; `extends { }` a factory message named `extends`; `with { }` a unary message `with` in the clause; `object` as a name (`object foo`, `object := 1` refused as `:=` is), `public class { }` a method `class`.
- [ ] Steps as Task 11; commit `feat(syntax): NewspeakNext's contextual words`.

### Task 14: Types

- `<T>` with every closing `>` its own token (the split of `r[syntax.closing-angle]` is not NewspeakNext's); the tuple type `<[A. B]>`, the block type `<{:A | R}>`; `satisfies` in type parameters and where clauses; no `<:` (the lexer gives `<`, `:`).
- Rules: `syntax.next.type`, `syntax.next.type-parameters`, `syntax.next.where-clause`, `syntax.next.closing-angle`.
- Tests: `same_tree` for `[K satisfies Comparable, V]` / `[K <: Comparable, V]`, `<[A. B]>` / `<{A. B}>`, `<{:A | R}>` / `<[:A | R]>`; refusals `<Integer>= 1`, `<T>|`, `<x: <y: 1>>`, `[K <: C]`.
- [ ] Steps as Task 11; commit `feat(syntax): NewspeakNext's types`.

### Task 15: The bars

- A delimiter `|` is the token `|`: closure parameters ending apart from temporaries `{:x | | t | t}`; a simultaneous section `|| a = 1. b = 2 ||`; `| | a | |` refused; the join of `r[syntax.double-bar-selector]` and the split of `r[syntax.vertical-bar]` not NewspeakNext's; a binary method `||` or `|||` declared in the members group.
- Rules: `syntax.next.slot-section`, `syntax.next.vertical-bar`.
- Tests: `same_tree` for `{:x | | t | t}` / `[:x | | t | t]`, `{:x || t | t}` refused in NewspeakNext, `|| a = 1 ||` / `|| a = 1 ||`, `||| other { }` a binary method.
- [ ] Steps as Task 11; commit `feat(syntax): NewspeakNext's bars`.

### Task 16: Interpolation, object literals and the parenthesized receiver in the tree

**Interfaces:**
- Produces: `ExpressionKind::Interpolation(Box<Interpolation>)` with `pub struct Interpolation { pub parts: Vec<InterpolationPart>, pub span: Span }` and `pub enum InterpolationPart { Text { value: String, text: String, span: Span }, Expression(Expression) }` (the text parts decoded by `literal_values`); `SuperclassClause::receiver` becoming `pub enum SuperclassReceiver { Name { prefix: Option<SuperclassPrefix>, name: Identifier }, Parenthesized(Box<Parenthesis>) }`, every reader of `receiver`/`prefix` adjusted; an object literal parsed into `ExpressionKind::ObjectLiteral(Box<ObjectLiteral>)`, `pub struct ObjectLiteral { pub superclass: Option<SuperclassClause>, pub body: ClassBody, pub span: Span }`, refused by the tree under `r[syntax.gap.object-literal]`.
- The gap `syntax.gap.interpolation` of Task 8 is removed; rules `syntax.next.interpolation`, `syntax.next.inheritance-clause.parenthesized`, `syntax.next.object-literal` (its tree refused by the gap, as Newspeak3's).
- The resolver and the compiler refuse a parenthesized receiver and an interpolation until Tasks 19 and 20 as a deferred literal (`Literal::Unbuilt`, `r[vm.compiler.total]`), never a panic.
- Tests: `"x = \(x)!"` → Text, Expression, Text; nested; `"\(a)\(b)"` with an empty middle; `class W extends (platform ui) Panel { } { }`; `object { }`, `object extends P with M { }` refused under the gap; `object` alone a name.
- [ ] Steps as Task 11; commit `feat(syntax): interpolation, object literals and the parenthesized receiver in NewspeakNext's tree`.

### Task 17: The grammar across the board

**Files:**
- Modify: `xtask/src/syntax_differential.rs`, `xtask/src/generated_programs.rs` (NewspeakNext's frames: a module, a class header, an instance side, a code body), `xtask/src/long_inputs.rs` (NewspeakNext's braces at 128 and 129 levels, a chain of 100,000 messages, an interpolation nested 10,000 deep), `crates/ns-syntax/tests/recovery.rs` (Review Focus 4's half-written modules)
- Modify: `docs/spec/language/grammar.md` (`syntax.dialect` restated: the dialects' grammars differ where a `syntax.next.*` rule says), `docs/spec/appendix/` (the differences from Bracha's Newspeak: NewspeakNext), `docs/design/frontend.md` ("The module header", "Recovery"), `docs/design/formal-model.md` (the grammar of two dialects)

- [ ] **Step 1: Write** the recovery tests: an unclosed `{` at end of file, `class A extends` and nothing, an unterminated interpolation; each answers a module whose properties decision 16 states.
- [ ] **Step 2: Run** `cargo xtask gates commit lean analyzer` — PASS; disagreements fixed.
- [ ] **Step 3: Commit** `test: NewspeakNext's grammar in the differential runs and the long inputs`.

## Part C: what NewspeakNext means

### Task 18: `Object>>asString`

**Files:**
- Modify: `crates/ns-runtime/core-library/Kernel.ns` (`Object`'s `asString`, documented to the shipped standard, LF line endings), `crates/ns-runtime/tests/fixtures/golden-image.bin` (by `regenerate_the_golden_fixture`), `docs/spec/language/semantics.md` or `runtime.md` where `printString` is stated
- Test: `goldens/library/object_as_string.ns` with its `.toml`

- [ ] **Step 1: Write** the golden: `Object new asString = Object new printString`, a class with its own `printString` answering it through `asString`, `'abc' asString`, `#abc asString`, `42 asString`, `true asString` unchanged.
- [ ] **Step 2: Run** `cargo nextest run -E 'test(object_as_string)'` — FAIL (`doesNotUnderstand: #asString`).
- [ ] **Step 3: Implement**; regenerate the fixture; `cargo run -p ns-analyzer -- fmt crates/ns-runtime/core-library`.
- [ ] **Step 4: Run** `cargo xtask gates commit` — PASS. **Step 5: Commit** `feat(library): Object answers asString as its printString`.

### Task 19: Interpolation runs

**Files:**
- Modify: `crates/ns-runtime/src/compiler/lower.rs`, `crates/ns-runtime/src/compiler/reference.rs`, the resolver where it walks expressions (`crates/ns-runtime/src/resolver/`), `crates/ns-runtime/src/debugger/metadata/` where it walks expressions, `crates/ns-analyzer/src/expression_at.rs`, `breakable.rs`
- Modify: `docs/spec/language/semantics.md` (`semantics.interpolation`: the value of `'h\(e)t'` is that of `'h' , e asString , 't'`, evaluated left to right, each expression once), `docs/design/compiler.md`
- Test: `goldens/language/syntax/newspeaknext_interpolation.ns`

**Interfaces:**
- Consumes: Task 16's `Interpolation`, Task 18's `asString`.
- Produces: both lowerings lower an interpolation as the sends of `semantics.interpolation`, the text parts as String literals; the debugger's statements and the hover's expression see the interpolated expressions.

- [ ] **Step 1: Write** the golden (a NewspeakNext module): `"x = \(3 + 4)!"`, nested, an expression with effects run once and in order (a counter), an object with its own `printString`, an empty text part; and `expression_at` on a name inside `\( )`.
- [ ] **Step 2: Run** — FAIL (the deferred literal of Task 16 raises).
- [ ] **Step 3: Implement** in both lowerings; remove Task 16's deferral for interpolation.
- [ ] **Step 4: Run** `cargo xtask gates commit analyzer` — PASS. **Step 5: Commit** `feat(compiler): NewspeakNext's interpolation`.

### Task 20: The parenthesized superclass receiver runs (issue 430)

- [ ] **Step 1: Decide with the user** (`making-design-decisions`, one question each, laid out in full in text first): when the receiver is evaluated and in which scope; whether the factory's arguments are visible in it; what `outer` and `self` mean inside the parentheses; how the complete install evaluates a changed clause again and what a receiver with effects means there; how an image records such a class. Record the answers in issue 430's body.
- [ ] **Step 2: Write the plan's steps for the decided design into this task** (files: `crates/ns-runtime/src/interpreter/nested.rs` `build_applied_levels`, `interpreter/install/superclasses.rs`, the resolver, both lowerings, `image/` if the decision touches it; tests: goldens under `goldens/language/class/` with `rules`, an install test beside issue 406's, an image round trip) and have the user confirm them.
- [ ] **Step 3: Implement them test first**; `docs/spec/language/semantics.md` and `runtime.md` gain the rules; `docs/design/object-model.md` and `liveness-and-reflection.md` describe it; remove Task 16's deferral for the receiver.
- [ ] **Step 4: Run** `cargo xtask gates commit` — PASS; close issue 430 (`filing-an-issue`, `### Resolution`, `### Rationale`) and drop its clause from every `Open:` paragraph.
- [ ] **Step 5: Commit** `feat(runtime): a superclass clause's parenthesized receiver`.

### Task 21: NewspeakNext's goldens

**Files:**
- Create: under `goldens/language/syntax/`, `newspeaknext_numbers.ns`, `newspeaknext_strings.ns`, `newspeaknext_raw_strings.ns`, `newspeaknext_multi_line_strings.ns`, `newspeaknext_classes.ns` (header, `extends`, `with`, the three groups, the class side, nested classes, contextual words as method names), `newspeaknext_types.ns`, `newspeaknext_blocks_and_tuples.ns`, `newspeaknext_slots.ns` (simultaneous sections, lazy slots), each with its `.toml` and `rules`

- [ ] **Step 1: Write** each, printing the values through `platform transcript`; check every printed line by hand against the rules; record with `NS_NEXT_NO_JIT=1`; `cargo run -p ns-analyzer -- fmt goldens/language/syntax`.
- [ ] **Step 2: Run** `cargo xtask gates commit lean` — PASS. **Step 3: Commit** `test: NewspeakNext's goldens`.

## Part D: the tools

### Task 22: The printer of both dialects, finished

**Files:**
- Modify: `crates/ns-syntax/src/printer/` (strings printed as written, the multi-line and raw forms kept, interpolations, every NewspeakNext node), `crates/ns-analyzer/tests/formatting_gate.rs` (walks the NewspeakNext goldens as the others)
- Modify: `docs/design/formatting.md` (NewspeakNext's layout: braces, the header on one line until it is too wide, `extends`/`with` breaking as keyword messages do)
- Test: `crates/ns-syntax/tests/format_properties.rs` (`format` is idempotent and keeps the abstract syntax over every NewspeakNext golden and fixture), `format_rules.rs`

- [ ] **Step 1: Write** the properties over NewspeakNext sources. **Step 2: Run** — FAIL where an arm is missing. **Step 3: Implement**. **Step 4: Run** `cargo xtask gates commit lean analyzer` — PASS. **Step 5: Commit** `feat(syntax): the printer finished for NewspeakNext`.

### Task 23: The converter

**Files:**
- Create: `crates/ns-syntax/src/convert.rs` (`pub fn convert(module: &Module, to: Dialect) -> Result<Module, Vec<Diagnostic>>`, re-exported, and `pub fn convert_source(source: &str, to: Dialect) -> Result<String, Vec<Diagnostic>>`, which parses, converts and prints)
- Modify: `crates/ns-analyzer/src/commands/` (`fmt --to <dialect>`, with `--check`), `crates/ns-analyzer/src/server.rs` (a command `newspeak.convertDialect` through `workspace/executeCommand`, answering the edit), the plugin (an action "Convert to NewspeakNext/Newspeak3" calling it), `docs/design/editor-support.md`, `docs/design/formatting.md` (the converter), `docs/spec/language/grammar.md` (`syntax.next.conversion`: what each direction refuses, under which rule)
- Test: `crates/ns-syntax/tests/convert.rs`, `crates/ns-cli/tests/converted_goldens.rs`, `crates/ns-analyzer/tests/` for the command

**Interfaces:**
- Produces: to NewspeakNext the language id `NewspeakNext`, strings re-spelled by LS1, `16r` numbers kept as written, `<:` → `satisfies`; to Newspeak3 escapes to characters, `0x1F` → `16r1F`, `1_000` → `1000`, `satisfies` → `<:`, refusals: a parenthesized receiver, an object literal's form only NewspeakNext writes, a selector Newspeak3 cannot lex (`|||`), a string with a code point NC1 names.
- **Decide with the user before Step 3** (one question, laid out in text first): whether an interpolation going to Newspeak3 is written as its meaning, `('h' , e asString , 't')`, or refused; the round-trip property below is stated for the answer.

- [ ] **Step 1: Write the failing tests** `strings_go_over_readably` (`'it''s'` → `"it's"`, `'say "hi" it''s'` → `'say "hi" it\'s'`, `'C:\temp'` → `r'C:\temp'`, a string with a line break → `"""`, with both → `r"""`), `escapes_come_back_as_characters`, `an_invisible_code_point_is_refused_going_to_newspeak3` (`\0`, `\r`, `\u{202E}`), `numbers_and_bounds_convert`, `what_has_no_form_is_refused_with_its_place`; `every_golden_and_corpus_module_round_trips` (Newspeak3 → NewspeakNext → Newspeak3: the abstract syntax equal); in `converted_goldens.rs` `every_converted_golden_runs_to_its_outcome` (each Newspeak3 golden converted to NewspeakNext runs to its `.toml`'s status, stdout and stderr under both lowerings).
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement**. **Step 4: Run** `cargo xtask gates commit analyzer` — PASS.
- [ ] **Step 5: Commit** `feat(analyzer): convert a module between Newspeak3 and NewspeakNext`.

### Task 24: The analyzer reads NewspeakNext

**Files:**
- Modify: `crates/ns-analyzer/src/semantic_tokens.rs` (the contextual words as keywords where the tree reads them so, interpolation parts), `folding.rs` (braces), `document_symbols.rs`, `hover.rs`, `method_names.rs`, `radix_sign.rs` (its fix writes `-0x1F`'s form in NewspeakNext and is offered only where the dialect has the warning), `module_metadata.rs`, `hints/edits.rs` (the hints' edits written in the module's dialect)
- Test: each module's tests, one NewspeakNext case per feature, and the `hints` profile (`cargo xtask gates analyzer`)

- [ ] **Step 1: Write the failing tests** `semantic_tokens_mark_contextual_words_in_newspeaknext` (`class`, `extends`, `with`, `satisfies` keywords where they begin a declaration, a name where a method is named `class`), `folding_ranges_follow_braces`, `document_symbols_of_a_newspeaknext_module`, `method_names_of_a_newspeaknext_module` (the tools' names as for Newspeak3), `hints_edit_in_the_modules_dialect` (a local's first value moved into its declaration in `{ }`).
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement**. **Step 4: Run** `cargo xtask gates commit analyzer` — PASS. **Step 5: Commit** `feat(analyzer): NewspeakNext in the language server`.

### Task 25: The plugin reads NewspeakNext

**Files:**
- Modify: `editors/jetbrains/src/main/kotlin/io/github/bstrauss/newspeak/editor/NewspeakBraceMatcher.kt`, `NewspeakIndentation.kt`, `NewspeakQuoteHandler.kt` (both quotes, `"""`, raw strings), `NewspeakOneLineMethodFolding.kt` (a method `{ }` without `=`), `NewspeakSpellcheckingStrategy.kt` (the new string kinds), `highlighting/NewspeakSyntaxHighlighter.kt`, `structure/` where it reads the header, `docs/design/editor-support.md`
- Test: the plugin's tests (`editors/jetbrains/src/test/`), one NewspeakNext case each

- [ ] **Step 1: Write the failing tests** for brace matching in a NewspeakNext body, Enter inside `{ }` indenting, typing `"` closing a string and `"""` opening a multi-line one, folding a one-line `foo { ^1 }`, an interpolation highlighted as string with its expression as code.
- [ ] **Step 2: Run** `gradlew --no-daemon check` in `editors/jetbrains/` — FAIL. **Step 3: Implement**. **Step 4: Run** `cargo xtask gates commit` — PASS. **Step 5: Commit** `feat(plugin): NewspeakNext in the editor`.

### Task 26: The documentation and issue 421

**Files:**
- Modify: `CLAUDE.md` (the `ns-syntax` paragraph: NewspeakNext's lexical structure and grammar are its own, the converter; the `formal-model/` paragraph: the lexical model takes the dialect, the grammar of two dialects; the analyzer's `fmt --to`), `docs/design/README.md` (the map), `docs/PROGRESS.md`, `docs/OPEN-WORK.md` ("Next"), `docs/ROADMAP.md` where it names issue 421
- Modify: `docs/issues/0421-newspeaknext-has-no-syntax-of-its-own.md` (closed: `### Resolution` what was built, with its rules, files and commits; `### Rationale` the decisions and why, from the issue's own record), every `Open:` paragraph naming it
- Create: a `design-question` issue for the class body's layout (2b), with the user's objection and the options discussed (`filing-an-issue`), named by `OPEN-WORK.md`

- [ ] **Step 1: Write** them; `cargo xtask issues`, `cargo xtask issues --check` — PASS; `cargo xtask spec` — PASS.
- [ ] **Step 2: Commit** `docs: NewspeakNext's syntax built, issue 421 closed`.
