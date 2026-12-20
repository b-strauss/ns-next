//! The style rules of `docs/design/formatting.md`, one test per rule the
//! printer decides, for declarations, expressions and comments.

use indoc::indoc;
use ns_syntax::LineEnding;

fn formatted(source: &str) -> String {
    match ns_syntax::format(source) {
        Ok(text) => text,
        Err(diagnostics) => panic!("{diagnostics:?}"),
    }
}

/// `statements` as the body of a method `m` of a class `A`, unformatted.
fn in_method(statements: &str) -> String {
    format!("class A = () (\npublic m = (\n{statements}\n)\n)\n")
}

/// What `in_method` formats to when the body formats to `lines` (each line
/// ending with a line break, indented from column 0).
fn method_text(lines: &str) -> String {
    let body: String = lines
        .lines()
        .map(|line| {
            if line.is_empty() {
                "\n".to_string()
            } else {
                format!("    {line}\n")
            }
        })
        .collect();
    format!("class A = () (\n  public m = (\n{body}  )\n)\n")
}

#[test]
fn rule_12_a_long_binary_chain_breaks_before_each_operator() {
    let input = in_method(
        "message:: 'expected ' , expected printString , ' but got ' , actual printString , ' instead of it'",
    );
    let expected = method_text(indoc! {"
        message:: 'expected '
            , expected printString
            , ' but got '
            , actual printString
            , ' instead of it'.
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_13_block_arguments_hug_their_keywords() {
    let input =
        in_method("count > limit ifTrue: [ self reset. ^nil ] ifFalse: [ count:: count + 1 ]");
    let expected = method_text(indoc! {"
        count > limit ifTrue: [
          self reset.
          ^nil.
        ] ifFalse: [
          count:: count + 1.
        ].
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_13_a_keyword_message_that_does_not_fit_breaks_after_the_first_keyword() {
    let input = in_method(
        "result:: dictionary at: someRatherLongKeyName ifAbsent: someRatherLongDefaultValue ifPresent: transformation",
    );
    let expected = method_text(indoc! {"
        result:: dictionary at: someRatherLongKeyName
            ifAbsent: someRatherLongDefaultValue
            ifPresent: transformation.
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_14_cascades_always_break() {
    let input = in_method("stream nextPutAll: 'a'; print: 3; yourself");
    let expected = method_text(indoc! {"
        stream
            nextPutAll: 'a';
            print: 3;
            yourself.
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_15_blocks_are_tight_and_one_line_only_with_one_statement() {
    assert_eq!(
        formatted(&in_method("items do: [ :each | each reset ]")),
        method_text("items do: [:each | each reset].\n")
    );
    let expected = method_text(indoc! {"
        items do: [:each |
          each reset.
          each start.
        ].
    "});
    assert_eq!(
        formatted(&in_method("items do: [:each | each reset. each start]")),
        expected
    );
    assert_eq!(
        formatted(&in_method("x:: [ ]. y:: [ :each | ]")),
        method_text("x:: [].\ny:: [:each |].\n")
    );
}

#[test]
fn rule_15_a_block_with_temporaries_is_multi_line() {
    let expected = method_text(indoc! {"
        items do: [:each |
          |
            sum
          |
          sum:: each * 2.
          total:: total + sum.
        ].
    "});
    assert_eq!(
        formatted(&in_method(
            "items do: [:each | | sum | sum:: each * 2. total:: total + sum]"
        )),
        expected
    );
}

#[test]
fn rule_15_a_receiver_block_opens_at_the_line_end() {
    let expected = method_text(indoc! {"
        [
          self step.
          self isDone not.
        ] whileTrue.
    "});
    assert_eq!(
        formatted(&in_method("[self step. self isDone not] whileTrue")),
        expected
    );
}

#[test]
fn rule_16_parentheses_are_kept() {
    assert_eq!(
        formatted(&in_method("^( ( a foo ) bar )")),
        method_text("^((a foo) bar).\n")
    );
}

#[test]
fn rule_17_tuples_are_blocks_of_elements() {
    assert_eq!(
        formatted(&in_method("x:: { 1 . 2 . 3 . }")),
        method_text("x:: {1. 2. 3}.\n")
    );
    let expected = method_text(indoc! {"
        expected:: {
          'first element of a tuple that is long enough'.
          'second element of a tuple that is long enough'.
        }.
    "});
    assert_eq!(
        formatted(&in_method(
            "expected:: {'first element of a tuple that is long enough'. 'second element of a tuple that is long enough'}"
        )),
        expected
    );
}

#[test]
fn rule_18_literals_are_kept_as_written() {
    assert_eq!(
        formatted(&in_method("^{16r1F. #'foo'. 'it''s'. \"c\". 1.5e3}")),
        method_text("^{16r1F. #'foo'. 'it''s'. \"c\". 1.5e3}.\n")
    );
}

#[test]
fn rule_18_a_multi_line_string_is_not_reindented() {
    let input = "class A = () (\n        public m = ( ^'one\n  two' )\n)\n";
    let expected = "class A = () (\n  public m = (\n    ^'one\n  two'.\n  )\n)\n";
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_19_and_25_spacing() {
    assert_eq!(
        formatted(&in_method("count::count+1. a   <-:   foo. ^ x at:1")),
        method_text("count:: count + 1.\na <-: foo.\n^x at: 1.\n")
    );
}

#[test]
fn rule_12_a_long_unary_chain_puts_each_selector_on_its_own_line() {
    let input = in_method(
        "result:: someCollectionWithAVeryLongName asSortedCollection reversed asArray asOrderedCollection asSet",
    );
    let expected = method_text(indoc! {"
        result:: someCollectionWithAVeryLongName
            asSortedCollection
            reversed
            asArray
            asOrderedCollection
            asSet.
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn value_site_type_arguments_follow_their_receiver() {
    assert_eq!(
        formatted(&in_method("^Box[Integer]   new")),
        method_text("^Box[Integer] new.\n")
    );
}

#[test]
fn an_implicit_receiver_prints_nothing_and_an_explicit_self_is_kept() {
    assert_eq!(
        formatted(&in_method("foo:3. self   foo. bar baz")),
        method_text("foo: 3.\nself foo.\nbar baz.\n")
    );
}

#[test]
fn rule_19_a_setter_breaks_inside_its_value_never_after_the_colons() {
    let input = in_method(
        "someRatherLongVariableName:: firstOperandWithALongName + secondOperandWithALongName + thirdOperandName",
    );
    let expected = method_text(indoc! {"
        someRatherLongVariableName:: firstOperandWithALongName
            + secondOperandWithALongName
            + thirdOperandName.
    "});
    assert_eq!(formatted(&input), expected);
}

/// Outside in: the binary level breaks first and every operand that then
/// fits stays whole; only an operand still too long breaks its own chain.
#[test]
fn rule_12_an_operand_breaks_its_unary_chain_only_after_the_binary_level() {
    let input = in_method(
        "total:: firstValueWithALongName asFloat + anotherValueWithAVeryLongName asSortedCollection asOrderedCollection asArray reversed first asFloat + thirdValueWithAnEvenLongerName asFloat",
    );
    let expected = method_text(indoc! {"
        total:: firstValueWithALongName asFloat
            + anotherValueWithAVeryLongName
                asSortedCollection
                asOrderedCollection
                asArray
                reversed
                first
                asFloat
            + thirdValueWithAnEvenLongerName asFloat.
    "});
    assert_eq!(formatted(&input), expected);
}

/// A keyword message whose first line ends at a block's `[` keeps a
/// non-block argument after it on the `]` line.
#[test]
fn rule_13_a_short_block_hugs_when_the_message_does_not_fit_on_one_line() {
    let input = in_method(
        "collection inject: initialValueWithAVeryLongName into: [:accumulated :each | accumulated + each weightedValue]",
    );
    let expected = method_text(indoc! {"
        collection inject: initialValueWithAVeryLongName into: [:accumulated :each |
          accumulated + each weightedValue.
        ].
    "});
    assert_eq!(formatted(&input), expected);
}

/// When even the line up to the first `[` does not fit, the message breaks
/// by the keyword rule and each block is one line again where it fits.
#[test]
fn rule_13_a_message_too_long_to_hug_breaks_at_every_keyword() {
    let input = in_method(
        "someReceiverWithAVeryLongNameIndeed computeSomethingFrom: anArgumentWithAnotherLongName ifAbsent: [nil] ifPresent: [:found | found]",
    );
    let expected = method_text(indoc! {"
        someReceiverWithAVeryLongNameIndeed computeSomethingFrom: anArgumentWithAnotherLongName
            ifAbsent: [nil]
            ifPresent: [:found | found].
    "});
    assert_eq!(formatted(&input), expected);
}

/// A block or a tuple whose one statement or element breaks by itself has
/// no one-line form, though that statement hugs blocks of its own.
#[test]
fn rule_15_and_17_content_that_breaks_by_itself_opens_its_block_or_tuple() {
    let expected = method_text(indoc! {"
        action:: [:each |
          each isEmpty ifTrue: [
            each reset.
            each start.
          ].
        ].
        ^{
          items.
          condition ifTrue: [
            step.
            step.
          ].
        }.
    "});
    assert_eq!(
        formatted(&in_method(
            "action:: [:each | each isEmpty ifTrue: [each reset. each start]]. ^{items. condition ifTrue: [step. step]}"
        )),
        expected
    );
}

/// A block hugged by a message inside a later keyword argument, a binary
/// operand or a cascade's message opens its body two columns in from the
/// line the hugging starts on and closes at that line's indentation.
#[test]
fn rule_13_a_block_hugged_inside_an_argument_is_indented_from_its_line() {
    let expected = method_text(indoc! {"
        target at: 1 put: (items collect: [:each |
          each foo.
          each bar.
        ]).
        mapping
            at: #first put: 1;
            at: #button put: (chatButton: [
              toggle.
              refresh.
            ]).
        ^prefix , (items collect: [:each |
          each foo.
          each bar.
        ]).
    "});
    assert_eq!(
        formatted(&in_method(
            "target at: 1 put: (items collect: [:each | each foo. each bar]). mapping at: #first put: 1; at: #button put: (chatButton: [toggle. refresh]). ^prefix , (items collect: [:each | each foo. each bar])"
        )),
        expected
    );
}

/// The messages sent to a receiver that breaks by itself are decided again
/// on its last line, outside in: the keyword level breaks before its
/// binary argument, a unary run breaks when it does not fit.
#[test]
fn rule_12_the_messages_after_a_receiver_that_breaks_break_outside_in() {
    let expected = method_text(indoc! {"
        [
          self step.
          self other.
        ] on: SomeVeryLongExceptionClassName , AnotherLongExceptionClassName
            do: handlerWithAVeryLongNameIndeedAndMore.
        (target foo: [
          step.
          step.
        ])
            firstUnaryMessageName
            secondUnaryMessageName
            thirdUnaryMessageName
            fourthUnaryMessageName
            fifthUnaryMessageName.
    "});
    assert_eq!(
        formatted(&in_method(
            "[self step. self other] on: SomeVeryLongExceptionClassName, AnotherLongExceptionClassName do: handlerWithAVeryLongNameIndeedAndMore. (target foo: [step. step]) firstUnaryMessageName secondUnaryMessageName thirdUnaryMessageName fourthUnaryMessageName fifthUnaryMessageName"
        )),
        expected
    );
}

/// What follows a hugged block's `]` is measured again: a bare argument
/// there leaves the measuring to the next message that can break.
#[test]
fn rule_13_a_message_after_a_hugged_block_is_measured_again() {
    let input = in_method(
        "(button: icon action: [toggle. refresh] size: buttonSize) toolTip: (isFocused ifTrue: ['a rather long tool tip when focused'] ifFalse: ['another rather long tool tip'])",
    );
    let expected = method_text(indoc! {"
        (button: icon action: [
          toggle.
          refresh.
        ] size: buttonSize) toolTip: (isFocused ifTrue: [
          'a rather long tool tip when focused'.
        ] ifFalse: [
          'another rather long tool tip'.
        ]).
    "});
    assert_eq!(formatted(&input), expected);
}

/// A receiver that hugs a block of its own because it does not fit ends on
/// its `]` line, and the messages sent to it are decided there: the blocks
/// of a keyword message hug after `])`, a unary message follows it.
#[test]
fn rule_13_blocks_hug_after_a_receiver_that_hugs_its_own() {
    let input = in_method(indoc! {"
        ((rightCursor > right) or: [(leftCursor <= middle) and: [lessOrEqual value: (source at: leftCursor) value: (source at: rightCursor)]]) ifTrue: [target at: targetCursor put: (source at: leftCursor). leftCursor:: leftCursor + 1] ifFalse: [target at: targetCursor put: (source at: rightCursor). rightCursor:: rightCursor + 1].
        ((rightCursor > right) or: [(leftCursor <= middle) and: [lessOrEqual value: (source at: leftCursor) value: (source at: rightCursor)]]) not
    "});
    let expected = method_text(indoc! {"
        ((rightCursor > right) or: [
          (leftCursor <= middle) and: [
            lessOrEqual value: (source at: leftCursor) value: (source at: rightCursor).
          ].
        ]) ifTrue: [
          target at: targetCursor put: (source at: leftCursor).
          leftCursor:: leftCursor + 1.
        ] ifFalse: [
          target at: targetCursor put: (source at: rightCursor).
          rightCursor:: rightCursor + 1.
        ].
        ((rightCursor > right) or: [
          (leftCursor <= middle) and: [
            lessOrEqual value: (source at: leftCursor) value: (source at: rightCursor).
          ].
        ]) not.
    "});
    assert_eq!(formatted(&input), expected);
}

/// A message follows its receiver's last line only when that line ends on
/// a block's `]` the receiver opened at a line end: after a receiver broken
/// by the keyword rule, the outer level breaks first, whether or not an
/// argument of the receiver holds a block.
#[test]
fn rule_12_a_message_follows_only_a_receiver_that_ends_on_a_broken_block() {
    let input = in_method(indoc! {"
        (someReceiver withAVeryLongSelector: argumentNumberOne and: argumentNumberTwo and: (x ifTrue: [1] ifFalse: [2]) andMore: yy) printString.
        (someReceiver withAVeryLongSelector: argumentNumberOne and: argumentNumberTwo and: argumentThree andMore: yyyyyy) printString.
        transcript show: ([array replaceFrom: 1 to: 2 with: {1} startingAt: 1] on: kernel ArgumentError do: [:error | error argument]) printString; newLine.
        transcript show: ([array replaceFrom: 1 to: 2 with: {1} startingAt: 1] on: kernel ArgumentError do: [:error | error argument. error foo]) printString; newLine
    "});
    let expected = method_text(indoc! {"
        (someReceiver withAVeryLongSelector: argumentNumberOne
            and: argumentNumberTwo
            and: (x ifTrue: [1] ifFalse: [2])
            andMore: yy)
            printString.
        (someReceiver withAVeryLongSelector: argumentNumberOne
            and: argumentNumberTwo
            and: argumentThree
            andMore: yyyyyy)
            printString.
        transcript
            show: ([array replaceFrom: 1 to: 2 with: {1} startingAt: 1] on: kernel ArgumentError
                do: [:error | error argument])
                printString;
            newLine.
        transcript
            show: ([array replaceFrom: 1 to: 2 with: {1} startingAt: 1] on: kernel ArgumentError
                do: [:error |
                  error argument.
                  error foo.
                ]) printString;
            newLine.
    "});
    assert_eq!(formatted(&input), expected);
}

/// Whether a block in the receiver breaks for width or has to break (two
/// statements), the message after it is decided by the receiver's last
/// line alone: here `yy)`, so it goes on a continuation line of its own.
/// After a broken block's `]` or a multi-line string it follows on the line.
#[test]
fn rule_12_a_receiver_that_must_break_is_followed_like_one_that_breaks_for_width() {
    let input = in_method(indoc! {"
        (someReceiver withAVeryLongSelector: argumentNumberOne and: [someOtherObject doSomethingRatherLongWith: argumentNumberTwo] andMore: yy) printString.
        (someReceiver withAVeryLongSelector: argumentNumberOne and: [someOtherObject doSomething. argumentNumberTwo] andMore: yy) printString.
        (target foo: [step. step]) bar.
        'one
        two' size
    "});
    let expected = method_text(indoc! {"
        (someReceiver withAVeryLongSelector: argumentNumberOne and: [
          someOtherObject doSomethingRatherLongWith: argumentNumberTwo.
        ] andMore: yy)
            printString.
        (someReceiver withAVeryLongSelector: argumentNumberOne and: [
          someOtherObject doSomething.
          argumentNumberTwo.
        ] andMore: yy)
            printString.
        (target foo: [
          step.
          step.
        ]) bar.
    "});
    // The string's second line stays at column 0, as written.
    let expected = expected.replace("  )\n", "    'one\ntwo' size.\n  )\n");
    assert_eq!(formatted(&input), expected);
}

/// Block arguments hug after a receiver broken by the keyword rule, as
/// after any other: only the parts outside the block bodies must fit.
#[test]
fn rule_13_blocks_hug_after_a_receiver_broken_by_the_keyword_rule() {
    let input = in_method(
        "(someReceiver withAVeryLongSelector: argumentNumberOne and: argumentNumberTwo and: argumentThree andMore: yy) ifTrue: [a foo. b bar] ifFalse: [c foo]",
    );
    let expected = method_text(indoc! {"
        (someReceiver withAVeryLongSelector: argumentNumberOne
            and: argumentNumberTwo
            and: argumentThree
            andMore: yy) ifTrue: [
          a foo.
          b bar.
        ] ifFalse: [
          c foo.
        ].
    "});
    assert_eq!(formatted(&input), expected);
}

/// A receiver block too long for one line opens at the line end even with
/// one statement, and its messages follow its `]` (rule 15), the blocks of
/// a keyword message hugging there.
#[test]
fn rule_15_messages_follow_a_receiver_block_that_does_not_fit() {
    let input = in_method(indoc! {"
        [someObject withAVeryLongSelector: argumentNumberOne and: argumentNumberTwo and: argumentThreeee] value.
        [:each | each withAVeryLongSelector: argumentNumberOne and: argumentNumberTwo and: argumentThree] value: 3 value: [a foo. b bar]
    "});
    let expected = method_text(indoc! {"
        [
          someObject withAVeryLongSelector: argumentNumberOne
              and: argumentNumberTwo
              and: argumentThreeee.
        ] value.
        [:each |
          each withAVeryLongSelector: argumentNumberOne and: argumentNumberTwo and: argumentThree.
        ] value: 3 value: [
          a foo.
          b bar.
        ].
    "});
    assert_eq!(formatted(&input), expected);
}

/// Every alternative of a message with block arguments holds the blocks'
/// bodies; nesting such messages must not multiply them.
#[test]
fn deeply_nested_block_arguments_format_in_linear_time() {
    const LEVELS: usize = 30;
    let mut source = "step. step".to_string();
    for _ in 0..LEVELS {
        source = format!("condition ifTrue: [step. {source}]");
    }
    let mut lines = String::new();
    for level in 0..LEVELS {
        lines.push_str(&format!("{}condition ifTrue: [\n", "  ".repeat(level)));
        lines.push_str(&format!("{}step.\n", "  ".repeat(level + 1)));
    }
    lines.push_str(&format!("{}step.\n", "  ".repeat(LEVELS)));
    lines.push_str(&format!("{}step.\n", "  ".repeat(LEVELS)));
    for level in (0..LEVELS).rev() {
        lines.push_str(&format!("{}].\n", "  ".repeat(level)));
    }
    assert_eq!(formatted(&in_method(&source)), method_text(&lines));
}

/// A chain is lowered and laid out link by link: 100,000 links of a binary
/// and of a unary chain format on a 256 KiB stack.
#[test]
fn a_long_chain_formats_on_a_small_stack() {
    const LINKS: usize = 100_000;
    const STACK_BYTES: usize = 256 * 1024;
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(|| {
            for (link, continuation) in [(" + 1", "+ 1"), (" next", "next")] {
                let source = in_method(&format!("^1{}", link.repeat(LINKS)));
                let mut lines = String::from("^1\n");
                for _ in 1..LINKS {
                    lines.push_str(&format!("    {continuation}\n"));
                }
                lines.push_str(&format!("    {continuation}.\n"));
                assert!(formatted(&source) == method_text(&lines));
            }
        })
        .expect("spawn the formatting thread")
        .join()
        .expect("a long chain formats on a small stack");
}

#[test]
fn rule_2_the_prologue_as_written() {
    assert_eq!(
        formatted("Newspeak3 'Root' class A = () ()"),
        "Newspeak3\n'Root'\nclass A = () ()\n"
    );
    assert_eq!(formatted("class A = () ()"), "class A = () ()\n");
}

#[test]
fn rule_3_a_long_header_breaks_before_equals_then_at_every_keyword() {
    let input = "class NewspeakPrettyPrinter usingPlatform: platform ast: astModule parser: commonParser metadata: mdModule = Object new ()()";
    let expected = indoc! {"
        class NewspeakPrettyPrinter
            usingPlatform: platform
            ast: astModule
            parser: commonParser
            metadata: mdModule
            = Object new () ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_3_a_header_that_fits_after_breaking_before_equals() {
    let input = "class LongEnoughName usingPlatform: platform ast: astModule parser: commonParser metadata: mdModule = Object new ()()";
    // the pattern alone is 99 columns, the whole line 118
    let expected = indoc! {"
        class LongEnoughName usingPlatform: platform ast: astModule parser: commonParser metadata: mdModule
            = Object new () ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_3_a_header_that_fits_stays_on_one_line() {
    let input = "class Parser   usingPlatform:platform = Object new ( ) ( )";
    assert_eq!(
        formatted(input),
        "class Parser usingPlatform: platform = Object new () ()\n"
    );
}

#[test]
fn rule_5_slots_are_one_per_line_between_bars() {
    let input = "class Counter = ( | private count ::= 0. public step = 1. | ) ()";
    let expected = indoc! {"
        class Counter = (
          |
            private count ::= 0.
            public step = 1.
          |
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_5_simultaneous_slots_keep_their_double_bars() {
    let input = "class Pair = ( || first = 1. second ||) ()";
    let expected = indoc! {"
        class Pair = (
          ||
            first = 1.
            second.
          ||
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_6_header_initializer_expressions_are_one_per_line_with_periods() {
    let input = "class Counter = ( | count ::= 0. | count:: 1. self reset: count ) ()";
    let expected = indoc! {"
        class Counter = (
          |
            count ::= 0.
          |
          count:: 1.
          self reset: count.
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_7_members_keep_their_order_with_one_blank_line_between() {
    let input = "class A = () ( public b = ( ^2 ) public a = ( ^1 ) )";
    let expected = indoc! {"
        class A = () (
          public b = (
            ^2.
          )

          public a = (
            ^1.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_7_a_class_side_follows_the_instance_side() {
    let input = "class A = () ( public one = ( ^1 ) ) : ( public make = ( ^self new ) public two = ( ^2 ) )";
    let expected = indoc! {"
        class A = () (
          public one = (
            ^1.
          )
        ) : (
          public make = (
            ^self new.
          )

          public two = (
            ^2.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_7_a_nested_class_is_a_member_indented_one_level() {
    let input = "class Outer = () ( public first = ( ^1 ) private class Inner = ( | value = 3. | ) ( public value = ( ^value ) ) public last = ( ^2 ) )";
    let expected = indoc! {"
        class Outer = () (
          public first = (
            ^1.
          )

          private class Inner = (
            |
              value = 3.
            |
          ) (
            public value = (
              ^value.
            )
          )

          public last = (
            ^2.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_8_empty_parts() {
    assert_eq!(
        formatted("class Top = ( ) ( ) : ( )"),
        "class Top = () ()\n"
    );
    assert_eq!(formatted("class Top = ( | | ) ( )"), "class Top = () ()\n");
    assert_eq!(
        formatted("class Top = ( || || ) ( )"),
        "class Top = () ()\n"
    );
}

#[test]
fn rule_8_an_empty_header_with_members_below() {
    let input = "class Foo = ( ) ( public m = ( ) )";
    let expected = indoc! {"
        class Foo = () (
          public m = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_9_a_long_method_pattern_puts_each_keyword_on_its_own_line() {
    let input = "class A = () ( public copyReplaceFrom: start to: stop with: replacement startingAt: replacementStart ifAbsent: absentBlock = ( ^start ) )";
    let expected = indoc! {"
        class A = () (
          public copyReplaceFrom: start
              to: stop
              with: replacement
              startingAt: replacementStart
              ifAbsent: absentBlock = (
            ^start.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_9_unary_and_binary_patterns() {
    let input = "class A = () ( size = ( ^0 ) protected + other = ( ^other ) )";
    let expected = indoc! {"
        class A = () (
          size = (
            ^0.
          )

          protected + other = (
            ^other.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_10_temporaries_are_always_opened_up_and_an_empty_body_is_inline() {
    let input =
        "class A = () ( public m = ( | current | current:: 0. ^current ) public noop = ( ) )";
    let expected = indoc! {"
        class A = () (
          public m = (
            |
              current
            |
            current:: 0.
            ^current.
          )

          public noop = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_10_empty_temporaries_are_dropped() {
    let input = "class A = () ( public m = ( | | ^1 ) public noop = ( | | ) )";
    let expected = indoc! {"
        class A = () (
          public m = (
            ^1.
          )

          public noop = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_20_types_in_patterns_and_slots() {
    let input = "class Map <[K,V]> new: capacity<Integer> = ( | size<Integer> ::= 0. | ) ( public at: key<K> ^<V|Nil> = ( ^nil ) )";
    let expected = indoc! {"
        class Map <[K, V]> new: capacity <Integer> = (
          |
            size <Integer> ::= 0.
          |
        ) (
          public at: key <K> ^<V | Nil> = (
            ^nil.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_20_two_bracket_groups_in_one_annotation() {
    let input = "class List[E] = () ( public List[E]^<List[E]> = ( ^nil ) public reduce: function<[:RE def :RE|RE]> ^<Map[K,List[V]]> = ( ^nil ) )";
    let expected = indoc! {"
        class List[E] = () (
          public List[E] ^<List[E]> = (
            ^nil.
          )

          public reduce: function <[:RE def :RE | RE]> ^<Map[K, List[V]]> = (
            ^nil.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_20_a_where_clause_keeps_its_words_apart() {
    let input = "class R = () ( public reduce: function <[:RE :RE | RE]> ^<RE> where { C <: RE :: returnType of (receiverType) } = ( ^nil ) )";
    let expected = indoc! {"
        class R = () (
          public reduce: function <[:RE :RE | RE]> ^<RE> where { C <: RE :: returnType of (receiverType) } = (
            ^nil.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_24_a_lazy_slot_is_a_member_on_its_own_line() {
    let input = "class A = () ( lazy public cache = 3. public m = ( ^cache ) )";
    let expected = indoc! {"
        class A = () (
          lazy public cache = 3.

          public m = (
            ^cache.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_24_a_mixin_application_without_a_body_is_one_line() {
    assert_eq!(
        formatted("class Combined = Base <: Mixin ."),
        "class Combined = Base <: Mixin.\n"
    );
}

#[test]
fn rule_24_a_long_mixin_application_breaks_before_each_mixin_operator() {
    let input = "class Combined = SomeRatherLongSuperclassName <: FirstMixinWithAVeryLongName <: SecondMixinWithAnEvenLongerName.";
    let expected = indoc! {"
        class Combined
            = SomeRatherLongSuperclassName
            <: FirstMixinWithAVeryLongName
            <: SecondMixinWithAnEvenLongerName.
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_25_sends_in_superclass_clauses_and_statements() {
    let input = "class A = Base new: 1 + 2 with: #foo (| x = 'it''s' size. y = outer A. |) ( public m: arg = ( ^arg at: 1 put: 'a' , -2.5 ) )";
    let expected = indoc! {"
        class A = Base new: 1 + 2 with: #foo (
          |
            x = 'it''s' size.
            y = outer A.
          |
        ) (
          public m: arg = (
            ^arg at: 1 put: 'a' , -2.5.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn a_source_with_an_error_is_refused() {
    assert!(ns_syntax::format("class A = (").is_err());
    assert!(ns_syntax::format("class A = ( public m = ( ^").is_err());
}

#[test]
fn rule_23_the_first_line_ending_decides_every_line_ending() {
    let input = "class A = () (\r\n public one = ( ^1 )\n)";
    assert_eq!(
        formatted(input),
        "class A = () (\r\n  public one = (\r\n    ^1.\r\n  )\r\n)\r\n"
    );
    assert_eq!(LineEnding::first_in("a\rb\r\n"), LineEnding::CarriageReturn);
    assert_eq!(
        LineEnding::first_in("a\r\nb\n"),
        LineEnding::CarriageReturnLineFeed
    );
    assert_eq!(LineEnding::first_in("a\nb\r\n"), LineEnding::LineFeed);
    assert_eq!(LineEnding::first_in("a"), LineEnding::LineFeed);
    assert_eq!(LineEnding::CarriageReturn.as_str(), "\r");
}

#[test]
fn print_module_ends_with_one_line_ending() {
    let Ok(module) = ns_syntax::parse("class A = () ()\n\n\n") else {
        panic!("parses");
    };
    assert_eq!(
        ns_syntax::print_module(&module, LineEnding::CarriageReturnLineFeed),
        "class A = () ()\r\n"
    );
}

#[test]
fn rule_3_a_single_factory_keyword_goes_on_its_own_line() {
    let input = "class AVeryLongClassNameThatTakesUpQuiteSomeSpaceInTheHeader usingPlatformWithAVeryLongKeyword: platformParameterName = Object ()()";
    let expected = indoc! {"
        class AVeryLongClassNameThatTakesUpQuiteSomeSpaceInTheHeader
            usingPlatformWithAVeryLongKeyword: platformParameterName
            = Object () ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_3_a_mixin_chain_stays_on_the_equals_line_while_it_fits() {
    let input = "class Combined usingPlatform: platform ast: astModule = SomeRatherLongSuperclassName <: FirstMixin <: SecondMixin ()()";
    let expected = indoc! {"
        class Combined usingPlatform: platform ast: astModule
            = SomeRatherLongSuperclassName <: FirstMixin <: SecondMixin () ()
    "};
    assert_eq!(formatted(input), expected);
}

/// Outside in: the `<:` chain breaks before the superclass message does,
/// and that message breaks only when its own line is still too long -- a
/// continuation line of exactly 100 columns stays whole.
#[test]
fn rule_3_the_mixin_chain_breaks_before_the_superclass_message() {
    let input = indoc! {"
        class Outer = () (
        class Applied from: argument = Base withBase: (outer Outer evaluated: 'the superclass clause message here!' with: argument) <: First withFirst: (outer Outer evaluated: 'first' with: argument) () ()
        class Wider from: argument = Base withBase: (outer Outer evaluated: 'the superclass clause message here!!' with: argument) <: First withFirst: (outer Outer evaluated: 'first' with: argument) () ()
        )
    "};
    let expected = indoc! {"
        class Outer = () (
          class Applied from: argument
              = Base withBase: (outer Outer evaluated: 'the superclass clause message here!' with: argument)
              <: First withFirst: (outer Outer evaluated: 'first' with: argument) () ()

          class Wider from: argument
              = Base withBase: (outer Outer evaluated: 'the superclass clause message here!!'
                  with: argument)
              <: First withFirst: (outer Outer evaluated: 'first' with: argument) () ()
        )
    "};
    let output = formatted(input);
    assert_eq!(output, expected);
    assert_eq!(
        output.lines().nth(2).map(|line| line.chars().count()),
        Some(100)
    );
}

#[test]
fn rule_3_a_mixin_chain_too_long_for_the_equals_line_breaks_before_each_operator() {
    let input = "class Combined usingPlatform: platform = SomeRatherLongSuperclassName new <: FirstMixinWithAVeryLongName <: SecondMixinWithAnEvenLongerName ( | x = 1. | ) ()";
    let expected = indoc! {"
        class Combined usingPlatform: platform
            = SomeRatherLongSuperclassName new
            <: FirstMixinWithAVeryLongName
            <: SecondMixinWithAnEvenLongerName (
          |
            x = 1.
          |
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_3_a_factory_keeps_its_return_type_and_where_clause() {
    assert_eq!(
        formatted("class Box new: value<E> ^<Box[E]> where {E <: Object :: arg 1} = () ()"),
        "class Box new: value <E> ^<Box[E]> where { E <: Object :: arg 1 } = () ()\n"
    );
    let input = "class BoxWithALongerName new: initialValueWithAVeryLongParameterName <E> ^<Box[E]> where { E <: Object :: arg 1 } = Object new ()()";
    let expected = indoc! {"
        class BoxWithALongerName
            new: initialValueWithAVeryLongParameterName <E> ^<Box[E]> where { E <: Object :: arg 1 }
            = Object new () ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_3_a_nested_class_header_breaks_at_its_indentation() {
    let input = "class Outer = () ( class NewspeakPrettyPrinter usingPlatform: platform ast: astModule parser: commonParser metadata: mdModule = Object new ()() )";
    let expected = indoc! {"
        class Outer = () (
          class NewspeakPrettyPrinter
              usingPlatform: platform
              ast: astModule
              parser: commonParser
              metadata: mdModule
              = Object new () ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_5_an_explicit_protected_slot_keeps_its_modifier() {
    let input = "class A = ( | protected count = 0. private name. | ) ()";
    let expected = indoc! {"
        class A = (
          |
            protected count = 0.
            private name.
          |
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_24_a_lazy_slot_keeps_its_modifiers_in_written_order() {
    let input = "class A = () ( public lazy first = 1. lazy private second = 2. lazy third = 3. )";
    let expected = indoc! {"
        class A = () (
          public lazy first = 1.

          lazy private second = 2.

          lazy third = 3.
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_25_an_eventual_send_and_type_arguments_as_written() {
    let input = "class A = () ( public m = ( target <-: ping. target <-: at: 1 put: 2. ^(Box[Integer]) new: Box[Integer] new ) )";
    let expected = indoc! {"
        class A = () (
          public m = (
            target <-: ping.
            target <-: at: 1 put: 2.
            ^(Box[Integer]) new: Box[Integer] new.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_21_a_line_block_is_reindented_and_its_text_kept() {
    let input = indoc! {"
        class A = () (
                ///   indented text
                /// second
                public m = ()
        )
    "};
    let expected = indoc! {"
        class A = () (
          ///   indented text
          /// second
          public m = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_21_a_block_comment_moves_its_continuation_lines_with_it() {
    let input = indoc! {"
        class A = () (
                (* one
                   two *)
                public m = ()
        )
    "};
    let expected = indoc! {"
        class A = () (
          (* one
             two *)
          public m = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_21_a_trailing_comment_does_not_count_toward_the_width() {
    let statement = "x:: someReceiverWithAName at: firstArgumentValue put: secondArgumentValue.";
    let input = in_method(&format!(
        "{statement} /// a remark that pushes the line well past one hundred columns"
    ));
    let expected = method_text(&format!(
        "{statement} /// a remark that pushes the line well past one hundred columns\n"
    ));
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_21_a_line_comment_inside_an_expression_breaks_its_level() {
    let input = in_method(
        "result:: dictionary at: key /// the caller guarantees presence\n ifAbsent: [nil]",
    );
    let expected = method_text(indoc! {"
        result:: dictionary at: key /// the caller guarantees presence
            ifAbsent: [nil].
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_21_an_inline_comment_stays_between_its_tokens() {
    assert_eq!(
        formatted(&in_method("self foo: (* unused *) nil bar: 3")),
        method_text("self foo: (* unused *) nil bar: 3.\n")
    );
}

#[test]
fn rule_21_an_inline_comment_after_an_opening_delimiter_has_no_space_before_it() {
    assert_eq!(
        formatted(&in_method("^( (* x *) a)")),
        method_text("^((* x *) a).\n")
    );
}

#[test]
fn rule_21_metadata_stays_between_pattern_and_equals() {
    let input = "class A = () ( public foo: x (* :exemplar: A new foo: 3 *) = ( ^x ) )";
    let expected = indoc! {"
        class A = () (
          public foo: x (* :exemplar: A new foo: 3 *) = (
            ^x.
          )
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_21_a_trailing_comment_after_the_last_statement_follows_its_period() {
    let input = in_method("x foo.\n^x bar /// done");
    let expected = method_text(indoc! {"
        x foo.
        ^x bar. /// done
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_21_a_comment_dangling_before_a_closer_stays_inside() {
    let input = in_method("^x foo.\n(* nothing more *)");
    let expected = method_text(indoc! {"
        ^x foo.
        (* nothing more *)
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_4_the_class_comment_follows_the_open_parenthesis() {
    let input = "class Foo = Object new ( (* A counter. *) | private count ::= 0. | ) ()";
    let expected = indoc! {"
        class Foo = Object new (
          (* A counter. *)
          |
            private count ::= 0.
          |
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_4_a_comment_above_the_class_stays_directly_above_it() {
    let input = "(* The module. *)\n\nclass A = () ()";
    assert_eq!(formatted(input), "(* The module. *)\nclass A = () ()\n");
}

#[test]
fn rule_7_a_members_leading_comment_sits_below_the_blank_line() {
    let input = "class A = () ( one = ()\n /// The second.\n two = () )";
    let expected = indoc! {"
        class A = () (
          one = ()

          /// The second.
          two = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_8_a_part_with_only_a_comment_is_opened_up() {
    assert_eq!(
        formatted("class A = () () : ( (* nothing yet *) )"),
        "class A = () () : (\n  (* nothing yet *)\n)\n"
    );
}

#[test]
fn rule_8_an_empty_slot_list_holding_a_comment_is_kept() {
    let input = "class A = ( | (* none yet *) | ) ()";
    let expected = indoc! {"
        class A = (
          |
            (* none yet *)
          |
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_23_the_first_line_ending_decides() {
    assert_eq!(
        formatted("class A = () (\r\npublic m = ( ^1 ) )"),
        "class A = () (\r\n  public m = (\r\n    ^1.\r\n  )\r\n)\r\n"
    );
}

#[test]
fn rule_23_a_string_keeps_its_own_line_breaks() {
    let input = "class A = () (\r\npublic m = ( ^'a\nb' ) )";
    let expected = "class A = () (\r\n  public m = (\r\n    ^'a\nb'.\r\n  )\r\n)\r\n";
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_23_a_string_with_carriage_returns_alone_is_multi_line() {
    // Measured as one line, the string would push `, suffix` onto a line
    // of its own; its last line leaves room for it.
    let string = format!("'{}\r{}'", "a".repeat(60), "b".repeat(60));
    let input = in_method(&format!("^{string} , suffix"));
    assert_eq!(
        formatted(&input),
        method_text(&format!("^{string} , suffix.\n"))
    );
}

#[test]
fn rule_21_a_comment_between_receiver_and_message_keeps_its_line() {
    // Leading the message, after its receiver, it stood on a line of its
    // own: on the receiver's line, it would trail the receiver.
    let input = in_method("^receiver\n(* then *) message");
    let expected = method_text(indoc! {"
        ^receiver
            (* then *)
            message.
    "});
    assert_eq!(formatted(&input), expected);
}

#[test]
fn rule_21_a_comment_ending_the_line_before_a_value_continues_it_at_four() {
    let cases = [
        (
            "x foo: /// c\n1 bar: 2",
            "x foo: /// c\n    1\n    bar: 2.\n",
        ),
        // The comment breaks the binary level it stands in (rule 21).
        ("^3 + /// c\n4", "^3\n    + /// c\n        4.\n"),
        ("y:: /// c\n1", "y:: /// c\n    1.\n"),
        ("^ /// c\n1", "^ /// c\n    1.\n"),
    ];
    for (statement, lines) in cases {
        assert_eq!(formatted(&in_method(statement)), method_text(lines));
    }
}

#[test]
fn rule_21_a_comment_ending_the_line_before_a_slot_value_continues_it_at_four() {
    let input = "class A = ( | a = /// c\n 1. | ) ()";
    let expected = indoc! {"
        class A = (
          |
            a = /// c
                1.
          |
        ) ()
    "};
    assert_eq!(formatted(input), expected);
}

#[test]
fn rule_21_two_comments_between_delimiters_are_one_space_apart() {
    assert_eq!(
        formatted(&in_method("^[ (* a *) (* b *) ]")),
        method_text("^[(* a *) (* b *)].\n")
    );
}

#[test]
fn rule_21_a_comment_between_pattern_keywords_stands_at_the_continuation() {
    let input = "class A = () ( m: x\n/// c\n n: y = () )";
    let expected = indoc! {"
        class A = () (
          m: x
              /// c
              n: y = ()
        )
    "};
    assert_eq!(formatted(input), expected);
}

/// `input` formats to `expected`, and formatting that again changes
/// nothing.
fn formats_to_a_fixed_point(input: &str, expected: &str) {
    let once = formatted(input);
    assert_eq!(once, expected);
    assert_eq!(
        formatted(&once),
        once,
        "formatting again changed the output"
    );
}

/// A comment that ends the line after a chain's receiver forces the broken
/// form of the level after it, every link on its own continuation line,
/// whether it is written there as a `///` or as a `(* *)` the width broke
/// the chain at.
#[test]
fn rule_21_a_comment_trailing_a_chains_receiver_breaks_the_level_after_it() {
    let receiver = "a".repeat(48);
    let first = "b".repeat(44);
    let second = "c".repeat(30);
    formats_to_a_fixed_point(
        &in_method(&format!("^{receiver} (* c *) + {first} + {second}")),
        &method_text(&format!(
            "^{receiver} (* c *)\n    + {first}\n    + {second}.\n"
        )),
    );
    let cases = [
        (
            "^aaaa /// c\n+ bbbb + cccc",
            "^aaaa /// c\n    + bbbb\n    + cccc.\n",
        ),
        ("^x /// c\nfoo bar", "^x /// c\n    foo\n    bar.\n"),
        ("^x /// c\nfoo", "^x /// c\n    foo.\n"),
    ];
    for (statement, lines) in cases {
        formats_to_a_fixed_point(&in_method(statement), &method_text(lines));
    }
}

/// After a receiver that ends its line with a comment, a keyword message
/// starts a continuation line, as a unary or binary one does: at the
/// statement's indentation it would read as a new statement sending to the
/// implicit receiver. It is broken; a message hugging its blocks hugs
/// there, the blocks indented from that line.
#[test]
fn rule_21_a_keyword_message_after_a_receiver_ending_in_a_comment_continues_it() {
    let cases = [
        (
            "x /// c\nfoo: 1 bar: 2",
            "x /// c\n    foo: 1\n    bar: 2.\n",
        ),
        ("x /// c\nfoo: 1", "x /// c\n    foo: 1.\n"),
        (
            "x foo /// c\nbar: 1 baz: 2",
            "x foo /// c\n    bar: 1\n    baz: 2.\n",
        ),
        (
            "x /// c\nifTrue: [a. b] ifFalse: [c]",
            indoc! {"
                x /// c
                    ifTrue: [
                      a.
                      b.
                    ] ifFalse: [
                      c.
                    ].
            "},
        ),
        (
            "y:: x /// c\nifTrue: [a. b]",
            indoc! {"
                y:: x /// c
                    ifTrue: [
                      a.
                      b.
                    ].
            "},
        ),
    ];
    for (statement, lines) in cases {
        formats_to_a_fixed_point(&in_method(statement), &method_text(lines));
    }
}

/// A keyword part that a comment puts on a line of its own goes to the
/// continuation indentation, never the statement's: after a comment on a
/// line of its own leading the message, after one trailing the first
/// argument, and after one ending the line behind a hugged block.
#[test]
fn rule_21_a_keyword_after_a_comment_on_its_line_stands_at_the_continuation() {
    let cases = [
        (
            "x\n(* then *) foo: 1 bar: 2",
            "x\n    (* then *)\n    foo: 1\n    bar: 2.\n",
        ),
        (
            "^x foo: 1\n(* c *)\nbar: 2 baz: 3",
            "^x foo: 1\n    (* c *)\n    bar: 2\n    baz: 3.\n",
        ),
        (
            "^x foo: [a. b] /// c\nbar: 2",
            indoc! {"
                ^x foo: [
                  a.
                  b.
                ] /// c
                    bar: 2.
            "},
        ),
        (
            "^x foo: [a. b] /// c\nbar: [c. d]",
            indoc! {"
                ^x foo: [
                  a.
                  b.
                ] /// c
                    bar: [
                      c.
                      d.
                    ].
            "},
        ),
    ];
    for (statement, lines) in cases {
        formats_to_a_fixed_point(&in_method(statement), &method_text(lines));
    }
}

/// A comment beside a cascade's `;`, before or after it, trails the message
/// the `;` ends and is written after the `;`; one on a line of its own
/// between two messages stays there. Each is where it was after any number
/// of formats.
#[test]
fn rule_14_a_comment_beside_a_cascades_semicolon_stays_with_its_message() {
    let cases = [
        (
            "^x foo; /// c\nbar; baz",
            "^x\n    foo; /// c\n    bar;\n    baz.\n",
        ),
        ("^x foo /// c\n; bar", "^x\n    foo; /// c\n    bar.\n"),
        ("^x foo; (* c *) bar", "^x\n    foo; (* c *)\n    bar.\n"),
        ("^x foo (* c *); bar", "^x\n    foo; (* c *)\n    bar.\n"),
        ("^x foo;\n/// c\nbar", "^x\n    foo;\n    /// c\n    bar.\n"),
        (
            "^x foo\n(* c *)\n; bar",
            "^x\n    foo;\n    (* c *)\n    bar.\n",
        ),
        (
            "^x at: 1 put: 2; /// c\nyourself",
            "^x\n    at: 1 put: 2; /// c\n    yourself.\n",
        ),
        (
            "transcript print: a; /// c\nshow: ' '; print: b; newLine",
            indoc! {"
                transcript
                    print: a; /// c
                    show: ' ';
                    print: b;
                    newLine.
            "},
        ),
    ];
    for (statement, lines) in cases {
        formats_to_a_fixed_point(&in_method(statement), &method_text(lines));
    }
}

/// A selector that begins with `||` and goes on prints as the one selector
/// it is, in a pattern, a send and a cascade, and reads back the same.
// spec: syntax.double-bar-selector
#[test]
fn a_double_bar_selector_prints_as_one_selector() {
    let input = indoc! {"
        class A = () (
        public |||other = ( ^self||>other; ||= other )
        protected ||<= other = ( || x = other |||other. || ^x )
        )
    "};
    let expected = indoc! {"
        class A = () (
          public ||| other = (
            ^self
                ||> other;
                ||= other.
          )

          protected ||<= other = (
            ||
              x = other ||| other.
            ||
            ^x.
          )
        )
    "};
    formats_to_a_fixed_point(input, expected);
}

/// The anchors of the comments attached to the messages of the first
/// statement of `source`'s first method -- each message of a chain of
/// sends, or a cascade's second -- and to the method itself.
fn joined_selector_anchors(
    source: &str,
) -> (Vec<ns_syntax::ast::Anchor>, Vec<ns_syntax::ast::Anchor>) {
    use ns_syntax::ast::{ExpressionKind, StatementKind};
    let module = match ns_syntax::parse(source) {
        Ok(module) => module,
        Err(diagnostics) => panic!("{diagnostics:?}"),
    };
    let method = module
        .root_class
        .instance_side
        .methods()
        .next()
        .expect("a method");
    let anchors = |comments: &[ns_syntax::ast::AttachedComment]| -> Vec<ns_syntax::ast::Anchor> {
        comments.iter().map(|comment| comment.anchor).collect()
    };
    let mut messages = Vec::new();
    if let Some(statement) = method.body.statements.first() {
        let (StatementKind::Return(value) | StatementKind::Expression(value)) = &statement.kind;
        let mut expression = value;
        loop {
            match &expression.kind {
                ExpressionKind::Send(send) => {
                    messages.extend(anchors(&send.message.comments));
                    expression = &send.receiver;
                }
                ExpressionKind::Cascade(cascade) => {
                    messages.extend(anchors(&cascade.rest[0].comments));
                    break;
                }
                _ => break,
            }
        }
    }
    (messages, anchors(&method.comments))
}

/// A comment on its own line before a joined selector leads the message,
/// as before any other binary selector, and stays before it: the
/// attachment counts the selector's tokens as the one token the printer
/// writes.
// spec: syntax.double-bar-selector
#[test]
fn a_comment_before_a_joined_selector_stays_before_it() {
    use ns_syntax::ast::Anchor;
    let cases = [
        (
            "^self\n(* lead *)\n||| 1",
            indoc! {"
                ^self
                    (* lead *)
                    ||| 1.
            "},
        ),
        (
            "^self\n(* lead *)\n||> 1",
            indoc! {"
                ^self
                    (* lead *)
                    ||> 1.
            "},
        ),
        (
            "^self foo;\n(* lead *)\n||| 1",
            indoc! {"
                ^self
                    foo;
                    (* lead *)
                    ||| 1.
            "},
        ),
        (
            "^self\n(* lead *)\n||| 1 + 2",
            indoc! {"
                ^self
                    (* lead *)
                    ||| 1
                    + 2.
            "},
        ),
    ];
    for (statements, lines) in cases {
        let input = in_method(statements);
        let (message, method) = joined_selector_anchors(&input);
        assert_eq!(message, [Anchor::Before], "{statements}");
        assert!(method.is_empty(), "{statements}");
        formats_to_a_fixed_point(&input, &method_text(lines));
    }
}

/// In a chain of joined selectors a comment before the second leads the
/// second message.
// spec: syntax.double-bar-selector
#[test]
fn a_comment_inside_a_chain_of_joined_selectors_stays_in_place() {
    use ns_syntax::ast::Anchor;
    let input = in_method("^self ||| 1\n(* lead *)\n||| 2");
    let (message, method) = joined_selector_anchors(&input);
    assert_eq!(message, [Anchor::Before]);
    assert!(method.is_empty());
    formats_to_a_fixed_point(
        &input,
        &method_text(indoc! {"
            ^self
                ||| 1
                (* lead *)
                ||| 2.
        "}),
    );
}

/// A comment after a binary pattern's joined selector stays between the
/// selector and the parameter, wherever it stands: inline, and on a line
/// of its own.
// spec: syntax.double-bar-selector
// spec: syntax.message-pattern
#[test]
fn a_comment_after_a_pattern_s_joined_selector_stays_after_it() {
    use ns_syntax::ast::Anchor;
    let cases = [
        (
            "class A = () (\n||> (* d *) other = ( ^other )\n)\n",
            indoc! {"
                class A = () (
                  ||> (* d *) other = (
                    ^other.
                  )
                )
            "},
        ),
        (
            "class A = () (\n(* lead *)\n||| other = ( ^other )\n)\n",
            indoc! {"
                class A = () (
                  (* lead *)
                  ||| other = (
                    ^other.
                  )
                )
            "},
        ),
    ];
    let (_, method) = joined_selector_anchors(cases[0].0);
    assert_eq!(method, [Anchor::Inner(1)]);
    let (_, method) = joined_selector_anchors(cases[1].0);
    assert_eq!(method, [Anchor::Before]);
    for (input, expected) in cases {
        formats_to_a_fixed_point(input, expected);
    }
}

/// `text` is a NewspeakNext module the printer writes back as it is.
fn prints_as_written(text: &str) {
    let module = ns_syntax::parse(text).unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"));
    assert_eq!(ns_syntax::print_module(&module, LineEnding::LineFeed), text);
}

/// A NewspeakNext module is printed in its own brackets: its class's
/// three groups, its methods' bodies and its closures in braces, without
/// an `=` before a method's body, and its tuples in brackets, laid out as
/// Newspeak3's are.
// spec: syntax.next.class-body
// spec: syntax.next.method
// spec: syntax.next.block
// spec: syntax.next.tuple
// spec: syntax.next.type-arguments
#[test]
fn a_newspeaknext_module_prints_in_its_own_brackets() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A {
          |
            slot = 1.
          |
          slot.
        } {
          class Inner extends Object new {} {}

          public method at: index put: value {}

          public method empty {
            return {}.
          }

          public method run: list <List[Integer]> -> <Tuple> {
            |
              values = [1. 2. [3]].
            |
            list do: {:each | each}.
            return [values. {:x | x}. List[Integer] new. (1 + 2) * 3].
          }

          public method long {
            return [
              'a long element that does not fit on one line with the others'.
              'and another one that makes the tuple too long'.
            ].
          }
        } : {
          public method make {
            return self new.
          }
        }
    "});
    prints_as_written(indoc! {"
        NewspeakNext
        class A {} {
          /// A method's doc comment.
          method m (* before the body *) {
            return {:x |
              |
                t
              |
              t:: x.
              t.
            }.
          }
        }
    "});
}

/// A NewspeakNext module written in another layout is printed in the one
/// layout, its own brackets kept.
// spec: syntax.next.method
// spec: syntax.next.block
#[test]
fn a_newspeaknext_module_formats_to_its_layout() {
    assert_eq!(
        formatted("NewspeakNext class A {} { method m { return {:x | x} value: [1.2] } }"),
        indoc! {"
            NewspeakNext
            class A {} {
              method m {
                return {:x | x} value: [1.2].
              }
            }
        "}
    );
}

/// A NewspeakNext class header is printed without `=`: the factory's
/// pattern, `extends` and the superclass clause, `with` and each mixin's
/// clause, broken as Newspeak3's `=` and `<:` are.
// spec: syntax.next.class-declaration
// spec: syntax.next.inheritance-clause
// spec: syntax.next.mixin-application
#[test]
fn a_newspeaknext_class_header_prints_as_written() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A x: a extends S new: a with M1 m: a with M2 n: a {} {
          class Plain {} {}

          class Made new: value {} {}

          class Applied extends Object new with Mixin.

          class Long usingPlatform: platform
              extends Collection new: platform collections size
              with Enumerable over: platform
              with Printing in: platform transcript {} {}
        }
    "});
}

/// A NewspeakNext class header written in another layout is printed in
/// the one layout.
// spec: syntax.next.class-declaration
#[test]
fn a_newspeaknext_class_header_formats_to_its_layout() {
    assert_eq!(
        formatted("NewspeakNext class A  x:a   extends  S  with M {} {}"),
        indoc! {"
            NewspeakNext
            class A x: a extends S with M {} {}
        "}
    );
}

/// The contextual words print as written: `class` and `lazy` naming a
/// method, `extends` the factory's pattern, `with` a unary message before
/// the class body and `object` a name.
// spec: syntax.next.unreserved-word
#[test]
fn newspeaknext_contextual_words_print_as_written() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A extends {} {
          class Inner extends S with {} {}

          class Mixed extends S with M with {} {}

          method class {
            return object foo: object.
          }

          public method class: object {
            return object.
          }

          method lazy {
            return 1.
          }
        }
    "});
}

/// NewspeakNext's types print as written: a block type in braces, a bound
/// after `satisfies`, Bracha §6's type parameters, a where clause, and
/// every closing `>` apart from the token after it, so that nested
/// patterns close with `> >`.
// spec: syntax.next.type
// spec: syntax.next.type-parameters
// spec: syntax.next.where-clause
// spec: syntax.next.closing-angle
#[test]
fn newspeaknext_types_print_as_written() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A[K satisfies Comparable, V] {
          |
            slot <Integer> = 1.
            block <{:K :V | Boolean}>.
          |
        } {
          class Inner <[E, F]> {} {}

          method at: key <K> put: value <{V}> -> <{}> where { E satisfies B:: arg 1 } {
            return <x: <y: <z: 1> > >.
          }

          method each: action <{:K}> {
            return {:each <{R}> | each}.
          }
        }
    "});
}

/// A NewspeakNext tuple type is laid out as Newspeak3's is, its brackets
/// where Newspeak3 writes braces, and formats to a fixed point.
// spec: syntax.next.type
#[test]
fn a_newspeaknext_tuple_type_is_laid_out_as_newspeak3s() {
    let newspeak3 = formatted("class A = () ( m: p <{A. B}> ^<{}> = ( ^p ) )\n");
    let next =
        formatted("NewspeakNext\nclass A {} { method m: p <[A. B]> -> <[]> { return p } }\n");
    let pattern_line = |text: &str| -> String {
        match text.lines().find(|line| line.contains("m: p")) {
            Some(line) => line.to_string(),
            None => panic!("no method in {text}"),
        }
    };
    let expected = pattern_line(&newspeak3)
        .replace('{', "[")
        .replace('}', "]")
        .replace(" = (", " {")
        .replacen("m: p", "method m: p", 1)
        .replacen("^<", "-> <", 1);
    assert_eq!(pattern_line(&next), expected);
    formats_to_a_fixed_point(&next, &next);
}

/// NewspeakNext's bars print as written: a closure's parameters' `|`
/// apart from its temporaries', a simultaneous section's `||` and a
/// binary method named by bars.
// spec: syntax.next.vertical-bar
// spec: syntax.next.slot-section
#[test]
fn newspeaknext_bars_print_as_written() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A {
          ||
            a = 1.
            b = a.
          ||
        } {
          method ||| other {
            return {:x |
              |
                t
              |
              t:: x.
              t.
            }.
          }

          method || other {
            ||
              c = other.
            ||
            return c.
          }
        }
    "});
}

/// A comment in a NewspeakNext slot section stays where it stands: in an
/// empty simultaneous section, whose `||` is one token, and among the
/// slots and temporaries.
// spec: syntax.next.slot-section
#[test]
fn newspeaknext_slot_sections_hold_their_comments() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A {
          ||
            /// note
          ||
        } {
          method m {
            ||
              a = 1. /// after a
              /// before b
              b = 2.
            ||
            return {:x |
              | /// t
                t
              |
              t.
            }.
          }
        }
    "});
}

/// An interpolated string prints as written: its texts as their tokens
/// spell them, a multi-line one's lines and indentation among them, and
/// its expressions as any expression prints, an interpolated string
/// inside one too.
// spec: syntax.next.interpolation
#[test]
fn an_interpolation_prints_as_written() {
    prints_as_written(indoc! {r#"
        NewspeakNext
        class A {} {
          method greet: name {
            return 'hello \(name , '!') and \(1 + 2)\(name size)'.
          }

          method nested: x {
            return "a\("b\(x)c")d".
          }

          method lines: x {
            return """
              first \(x foo: 1)
              second \(x)
              """.
          }
        }
    "#});
}

/// A superclass clause's parenthesized receiver prints as written: the
/// expression in its parentheses, then the class's name, its type
/// arguments and its message, after `extends` and after `with`.
// spec: syntax.next.inheritance-clause.parenthesized
#[test]
fn a_parenthesized_receiver_prints_as_written() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A {} {
          class W extends (platform ui) Panel {} {}

          class B extends S with (mixins at: 1) M[T] new: 1 {} {}
        }
    "});
    assert_eq!(
        formatted("NewspeakNext class A {} { class W extends ( platform  ui )Panel {} {} }"),
        indoc! {"
            NewspeakNext
            class A {} {
              class W extends (platform ui) Panel {} {}
            }
        "}
    );
}

/// `source` formats to `expected`, which formats to itself and parses to
/// the tree `source` parses to.
fn formats_to_the_same_tree(source: &str, expected: &str) {
    formats_to_a_fixed_point(source, expected);
    let parsed = |text: &str| {
        ns_syntax::parse(text)
            .unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"))
            .without_positions()
    };
    assert_eq!(parsed(expected), parsed(source));
}

/// A one-line string stands on one line, its interpolations included: an
/// expression in one is laid out flat whatever the width -- a long keyword
/// send, a closure of several statements, a cascade, comments -- and a
/// one-line string inside a multi-line string's interpolation too, while
/// the multi-line string's own expressions break as any expression does.
// spec: syntax.next.interpolation
// spec: lex.next.string.interpolation
#[test]
fn a_one_line_strings_interpolation_prints_flat() {
    formats_to_the_same_tree(
        indoc! {r#"
            NewspeakNext class A {} { method m: x { return "value \(somethingVeryLongReceiverName withArgument: anotherVeryLongArgumentName andAnother: yetAnotherLongArgumentName) done" } }
        "#},
        indoc! {r#"
            NewspeakNext
            class A {} {
              method m: x {
                return "value \(somethingVeryLongReceiverName withArgument: anotherVeryLongArgumentName andAnother: yetAnotherLongArgumentName) done".
              }
            }
        "#},
    );
    formats_to_the_same_tree(
        indoc! {r#"
            NewspeakNext class A {} { method n: x { return "v \(x do: {:e | e print. e print}) w" } }
        "#},
        indoc! {r#"
            NewspeakNext
            class A {} {
              method n: x {
                return "v \(x do: {:e | e print. e print}) w".
              }
            }
        "#},
    );
    formats_to_the_same_tree(
        indoc! {r#"
            NewspeakNext class A {} { method o: x { return "a \(x foo; bar; baz) b" } }
        "#},
        indoc! {r#"
            NewspeakNext
            class A {} {
              method o: x {
                return "a \(x foo; bar; baz) b".
              }
            }
        "#},
    );
    formats_to_the_same_tree(
        indoc! {r#"
            NewspeakNext class A {} { method q: x { return 'a \(x (* comment *) foo (* two *)) b \({:y | | t | t:: y. t} value: 1)' } }
        "#},
        indoc! {r#"
            NewspeakNext
            class A {} {
              method q: x {
                return 'a \(x (* comment *) foo (* two *)) b \({:y | | t | t:: y. t} value: 1)'.
              }
            }
        "#},
    );
    formats_to_the_same_tree(
        indoc! {r#"
            NewspeakNext class A {} { method p: x { return """
              first \(x do: {:e | e print. "in \(e foo; bar) side" size. e print}) and \(x foo)
              """ } }
        "#},
        indoc! {r#"
            NewspeakNext
            class A {} {
              method p: x {
                return """
              first \(x do: {:e |
                  e print.
                  "in \(e foo; bar) side" size.
                  e print.
                }) and \(x foo)
              """.
              }
            }
        "#},
    );
}

/// A NewspeakNext method prints its word after its access modifier, on
/// either side.
// spec: syntax.next.method
#[test]
fn a_newspeaknext_method_prints_its_word() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A {} {
          private method at: index <Integer> -> <E> {
            return index.
          }
        } : {
          method new {
            return self.
          }
        }
    "});
}

/// A NewspeakNext return and return type print as written: `return ` and
/// ` -> `, for a method and for a factory.
// spec: syntax.next.return
// spec: syntax.next.return-type
#[test]
fn a_newspeaknext_return_prints_as_written() {
    prints_as_written(indoc! {"
        NewspeakNext
        class A new -> <A> extends S {} {
          method at: index <Integer> -> <Element> {
            return index.
          }

          method -> other -> <Association> {
            return other.
          }

          method find {
            items do: {:each | return each}.
            return nil.
          }
        }
    "});
}

/// NewspeakNext's literals print exactly as written (rule 18): an escape
/// stays an escape, a raw string keeps its `r` and its `#`s, a quoted
/// symbol its quotes, a number its separators and its base prefix, and a
/// multi-line string -- raw or not, a continuation among its lines --
/// keeps every line where it stood, so that its closing line's
/// indentation, which the lexer takes from every line, still gives the
/// value it gave, whether its statement stays or moves.
// spec: lex.next.string.escape
// spec: lex.next.string.raw
// spec: lex.next.string.raw.multi-line
// spec: lex.next.string.multi-line
// spec: lex.next.string.indentation
// spec: lex.next.string.continuation
// spec: lex.next.symbol.quoted
// spec: lex.next.number.separator
// spec: lex.next.number.prefix
#[test]
fn newspeaknext_literals_print_as_written() {
    prints_as_written(indoc! {r###"
        NewspeakNext
        class A {} {
          method strings {
            return [
              'it\'s\n\t\u{41}'.
              "say \"hi\"".
              r'C:\temp'.
              r#"say "hi""#.
              r##"a"#b"##.
              #'a b'.
              #"c d".
              #foo:bar:.
            ].
          }

          method numbers {
            return [1_000. 0x1F. 0o17. 0b1010. 16r1F. 1.5e10. 1_0.2_5].
          }

          method lines {
            return """
            first line \
            continued
              indented
            """.
          }

          method raw {
            return r#"""
            raw \n "here"
            """#.
          }
        }
    "###});
    formats_to_the_same_tree(
        indoc! {r#"
            NewspeakNext class A {} { method m: x { x at: 1 put: """
              text
                more
              """. return r"""
              \(x)
              """ } }
        "#},
        indoc! {r#"
            NewspeakNext
            class A {} {
              method m: x {
                x at: 1 put: """
              text
                more
              """.
                return r"""
              \(x)
              """.
              }
            }
        "#},
    );
}

/// An object literal, which `parse` refuses as a gap and the editor's
/// tree holds, prints as `object`, its clauses as a class header's and its
/// class body, its sides in braces.
// spec: syntax.next.object-literal
// spec: syntax.gap.object-literal
#[test]
fn an_object_literal_in_the_editors_tree_prints_as_a_class_after_its_name() {
    let source = indoc! {"
        NewspeakNext
        class A {} {
          method m {
            return object extends Base new with Mixin {
              | count = 0. |
            } {
              method count {
                return count.
              }
            }.
          }
        }
    "};
    let parsed = ns_syntax::parse_for_editor(source);
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.rule == "syntax.gap.object-literal"),
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(
        ns_syntax::print_module(&parsed.module, LineEnding::LineFeed),
        indoc! {"
            NewspeakNext
            class A {} {
              method m {
                return object extends Base new with Mixin {
                  |
                    count = 0.
                  |
                } {
                  method count {
                    return count.
                  }
                }.
              }
            }
        "}
    );
}

/// A NewspeakNext class header is one line while it fits the width; a
/// one-line header too wide breaks outside in, as rule 3 breaks
/// Newspeak3's -- before `extends` first, the `with` chain kept on the
/// `extends` line while it fits there, else before each `with` -- each
/// word at +4 as a broken keyword message's further keywords stand; and a
/// broken header that fits is joined onto one line again.
// spec: syntax.next.class-declaration
// spec: syntax.next.inheritance-clause
// spec: syntax.next.mixin-application
#[test]
fn a_newspeaknext_class_header_breaks_when_too_wide_and_joins_when_it_fits() {
    formats_to_the_same_tree(
        indoc! {"
            NewspeakNext class A {} {
            class Medium usingPlatform: platform extends Collection new: platform with Enumerable with Printing {} {}
            class Wide usingPlatform: platform extends Collection new: platform collections size with Enumerable over: platform with Printing in: platform transcript {} {}
            class Applied extends SomeRatherLongSuperclassName with FirstMixinWithAVeryLongName with SecondMixinWithAnEvenLongerName.
            }
        "},
        indoc! {"
            NewspeakNext
            class A {} {
              class Medium usingPlatform: platform
                  extends Collection new: platform with Enumerable with Printing {} {}

              class Wide usingPlatform: platform
                  extends Collection new: platform collections size
                  with Enumerable over: platform
                  with Printing in: platform transcript {} {}

              class Applied
                  extends SomeRatherLongSuperclassName
                  with FirstMixinWithAVeryLongName
                  with SecondMixinWithAnEvenLongerName.
            }
        "},
    );
    formats_to_the_same_tree(
        indoc! {"
            NewspeakNext class A {} {
            class Short usingPlatform: platform
                extends Object
                with Mixin {} {}
            class Applied
                extends Base
                with Mixin.
            }
        "},
        indoc! {"
            NewspeakNext
            class A {} {
              class Short usingPlatform: platform extends Object with Mixin {} {}

              class Applied extends Base with Mixin.
            }
        "},
    );
}

/// An inference expression's tokens are spaced as an expression's (rule
/// 20): a space between `arg`'s number and the unary `of` after it, and
/// between `arg` and a negative number.
// spec: syntax.where-clause
#[test]
fn rule_20_an_inference_spaces_its_numbers_in_newspeak3() {
    formats_to_the_same_tree(
        "class A = () ( m: p <Object> where { E <: B :: arg 1  of (arg 2), F :: arg  -3 } = ( ^p ) )\n",
        indoc! {"
            class A = () (
              m: p <Object> where { E <: B :: arg 1 of (arg 2), F :: arg -3 } = (
                ^p.
              )
            )
        "},
    );
}

/// NewspeakNext's inference expressions are spaced as Newspeak3's.
// spec: syntax.next.where-clause
#[test]
fn rule_20_an_inference_spaces_its_numbers_in_newspeaknext() {
    formats_to_the_same_tree(
        "NewspeakNext class A {} { method m: p <Object> where { E satisfies B :: arg 1  of (arg 2), F :: arg  -3 } { return p } }\n",
        indoc! {"
            NewspeakNext
            class A {} {
              method m: p <Object> where { E satisfies B :: arg 1 of (arg 2), F :: arg -3 } {
                return p.
              }
            }
        "},
    );
}

/// A tuple type is spaced as a tuple expression is (rules 17 and 20):
/// nothing inside its braces or the angles, a space after each `.`.
// spec: syntax.type
#[test]
fn rule_20_a_tuple_type_is_spaced_as_a_tuple_in_newspeak3() {
    formats_to_the_same_tree(
        "class A = () ( m: p < { A.B } > n: q <{ }> = ( ^p ) )\n",
        indoc! {"
            class A = () (
              m: p <{A. B}> n: q <{}> = (
                ^p.
              )
            )
        "},
    );
}

/// NewspeakNext's tuple type, in brackets, is spaced as Newspeak3's is,
/// in an annotation, a return type and a where clause's bound alike.
// spec: syntax.next.type
// spec: syntax.next.where-clause
#[test]
fn rule_20_a_tuple_type_is_spaced_as_a_tuple_in_newspeaknext() {
    formats_to_the_same_tree(
        "NewspeakNext class A {} { method m: p < [ A.B ] > -> <[ ]> where { E satisfies [ A.B ] :: arg 1 } { return p } }\n",
        indoc! {"
            NewspeakNext
            class A {} {
              method m: p <[A. B]> -> <[]> where { E satisfies [A. B] :: arg 1 } {
                return p.
              }
            }
        "},
    );
}

/// A parenthesized type is spaced as an expression in parentheses: `;`
/// with a space after it and none before (rule 25), and a space between
/// it and the type applied to it.
// spec: syntax.type
#[test]
fn rule_20_a_parenthesized_type_is_spaced_from_its_terms_in_newspeak3() {
    formats_to_the_same_tree(
        "class A = () ( m: p <(A;B / C)JS Array[String]> = ( ^p ) )\n",
        indoc! {"
            class A = () (
              m: p <(A; B / C) JS Array[String]> = (
                ^p.
              )
            )
        "},
    );
}

/// NewspeakNext's parenthesized type is spaced as Newspeak3's.
// spec: syntax.next.type
#[test]
fn rule_20_a_parenthesized_type_is_spaced_from_its_terms_in_newspeaknext() {
    formats_to_the_same_tree(
        "NewspeakNext class A {} { method m: p <(A;B / C)JS Array[String]> { return p } }\n",
        indoc! {"
            NewspeakNext
            class A {} {
              method m: p <(A; B / C) JS Array[String]> {
                return p.
              }
            }
        "},
    );
}
