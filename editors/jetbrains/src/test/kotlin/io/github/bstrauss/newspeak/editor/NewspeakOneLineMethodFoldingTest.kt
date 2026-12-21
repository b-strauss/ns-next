package io.github.bstrauss.newspeak.editor

import com.intellij.openapi.util.TextRange
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import io.github.bstrauss.newspeak.settings.NewspeakSettings

class NewspeakOneLineMethodFoldingTest : BasePlatformTestCase() {
    /** What each fold of `source` does, in order: the text it hides, then the text it shows; each opens collapsed. */
    private fun folds(source: String): List<Pair<String, String>> {
        val file = myFixture.configureByText("Module.ns", source)
        return NewspeakOneLineMethodFolding()
            .buildFoldRegions(file, myFixture.editor.document, false)
            .map { descriptor ->
                assertEquals(true, descriptor.isCollapsedByDefault())
                descriptor.range.substring(source) to descriptor.placeholderText!!
            }
    }

    private val oneLine = """
        class M = () (
          public size = (
            ^size_.
          )
        )
    """.trimIndent()

    fun testAOneLineMethodFoldsOntoItsHeadersLineAsJavasDoes() {
        assertEquals(listOf(" (\n    " to " ( ", "\n  )" to " )"), folds(oneLine))
    }

    fun testWithoutASpaceBeforeItsBracketTheFirstFoldStartsAtTheBracket() {
        assertEquals(
            listOf("(\n    " to "( ", "\n  )" to " )"),
            folds("class M = () (\n  public size =(\n    ^size_.\n  )\n)"),
        )
    }

    fun testItsTwoFoldsOpenTogether() {
        val file = myFixture.configureByText("Module.ns", oneLine)
        val descriptors = NewspeakOneLineMethodFolding().buildFoldRegions(file, myFixture.editor.document, false)
        assertNotNull(descriptors[0].group)
        assertSame(descriptors[0].group, descriptors[1].group)
    }

    fun testWithTheSettingOffThereAreNoFolds() {
        val state = NewspeakSettings.getInstance().state
        state.collapseOneLineMethods = false
        try {
            assertEmpty(folds(oneLine))
        } finally {
            state.collapseOneLineMethods = true
        }
    }

    fun testTheIndentationOfABracketStartingItsLineStaysOutside() {
        assertEquals(
            listOf("(\n    " to "( ", "\n  )" to " )"),
            folds("class M = () (\n  public size =\n  (\n    ^size_.\n  )\n)"),
        )
    }

    /**
     * The platform refuses a fold that partly overlaps one already in the editor. The server's fold of
     * the body (`folding.rs`, from the spaces before the `(` to the `)`) contains both of these, so every
     * fold is created whichever comes first: after a restart the server's is restored before them.
     */
    fun testTheServersFoldOfTheBodyAndTheseAreCreatedInEitherOrder() {
        val file = myFixture.configureByText("Module.ns", oneLine)
        val descriptors = NewspeakOneLineMethodFolding().buildFoldRegions(file, myFixture.editor.document, false)
        val server = TextRange(oneLine.indexOf(" (\n    ^"), oneLine.indexOf("  )") + 3)
        val ours = descriptors.map { it.range to it.placeholderText!! }
        for (order in listOf(listOf(server to " (...)") + ours, ours + listOf(server to " (...)"))) {
            val model = myFixture.editor.foldingModel
            model.runBatchFoldingOperation {
                model.allFoldRegions.forEach(model::removeFoldRegion)
                for ((range, placeholder) in order) {
                    assertNotNull(model.addFoldRegion(range.startOffset, range.endOffset, placeholder))
                }
            }
        }
    }

    fun testABodyOfTwoLinesDoesNotFold() {
        assertEmpty(folds("class M = () (\n  foo = (\n    a.\n    b.\n  )\n)"))
    }

    fun testABodyWithALineCommentOrOnlyACommentDoesNotFold() {
        assertEmpty(folds("class M = () (\n  foo = (\n    ^a. /// why\n  )\n)"))
        assertEmpty(folds("class M = () (\n  foo = (\n    (* nothing *)\n  )\n)"))
    }

    fun testAClassHeaderOfOneLineIsNoMethod() {
        assertEmpty(folds("class M = (\n  x foo.\n) ()"))
    }

    fun testABodyStartingOnTheHeadersLineIsLeftAlone() {
        assertEmpty(folds("class M = () (\n  foo = ( ^a.\n  )\n)"))
    }

    fun testAMethodTooLongFoldedIsLeftOpen() {
        val statement = "^" + "a".repeat(86) + "."
        // `  foo = ( ` is 10 columns and ` )` 2: a statement of 88 fits, one of 89 does not.
        assertEquals(2, folds("class M = () (\n  foo = (\n    $statement\n  )\n)").size)
        assertEmpty(folds("class M = () (\n  foo = (\n    ${statement}a\n  )\n)"))
    }

    fun testAnUnclosedBracketOnTheBodyLineIsNoOneLineBody() {
        assertEmpty(folds("class M = () (\n  foo = (\n    ^(a\n  )\n)"))
    }

    /** A NewspeakNext method begins with its word and has its body in braces, without `=`. */
    fun testAOneLineMethodWithItsWordFolds() {
        val source = """
            NewspeakNext
            class M {} {
              public method size {
                return size_
              }
              method at: index <Integer> -> <Integer> {
                return index
              }
            }
        """.trimIndent()
        assertEquals(
            listOf(" {\n    " to " { ", "\n  }" to " }", " {\n    " to " { ", "\n  }" to " }"),
            folds(source),
        )
    }

    /** A class's sides, a closure and a Newspeak3 method's shape are no NewspeakNext method. */
    fun testANewspeakNextBodyWithoutTheWordDoesNotFold() {
        assertEmpty(folds("NewspeakNext\nclass M {\n  | x = 1. |\n} {\n  method run {\n    list do: {:each |\n      each\n    }.\n    x\n  }\n}"))
        assertEmpty(folds("NewspeakNext\nclass M {} {\n  size = (\n    1\n  )\n}"))
    }

    /** A local named `method` stands in a method body, where no member begins, whatever its line reads. */
    fun testAStatementSendingToALocalNamedMethodDoesNotFold() {
        val source = """
            NewspeakNext
            class M {} {
              method run {
                | method = Array new: 1. |
                method at: 1 put: {
                  2
                }
              }
            }
        """.trimIndent()
        assertEmpty(folds(source))
    }

    /**
     * `lazy method = 2.` is a lazy slot named `method` (`r[syntax.next.unreserved-word]`):
     * only access modifiers stand before a method's word. The members after it are read as ever.
     */
    fun testALazySlotNamedMethodIsNoMethodAndTheMembersAfterItFold() {
        val source = """
            NewspeakNext
            class M {} {
              lazy method = 2.
              class Inner {} {
                method size {
                  return 1
                }
              }
              method run {
                return method
              }
            }
        """.trimIndent()
        assertEquals(
            listOf(" {\n      " to " { ", "\n    }" to " }", " {\n    " to " { ", "\n  }" to " }"),
            folds(source),
        )
    }

    /** A `.` inside a slot's brackets or parentheses ends no member, so a `method` after it begins none. */
    fun testADotInsideASlotsBracketsEndsNoMember() {
        val source = """
            NewspeakNext
            class M {} {
              x = [a. method].
              y = (b. method).
              class Inner {} {
                method size {
                  return 1
                }
              }
              method run {
                return x
              }
            }
        """.trimIndent()
        assertEquals(
            listOf(" {\n      " to " { ", "\n    }" to " }", " {\n    " to " { ", "\n  }" to " }"),
            folds(source),
        )
    }

    /** An object literal's sides and a nested class's class side hold members as the module's class does. */
    fun testAMethodOfAnObjectLiteralOrANestedClassFolds() {
        val source = """
            NewspeakNext
            class M {} {
              method make {
                return object {} {
                  method size {
                    return 1
                  }
                }
              }
              class Inner {} {
              } : {
                (* made *) method fresh -> <Inner> {
                  return self new
                }
              }
            }
        """.trimIndent()
        assertEquals(
            listOf(" {\n        " to " { ", "\n      }" to " }", " {\n      " to " { ", "\n    }" to " }"),
            folds(source),
        )
    }

    /** One line of many braces is read once: a walk back to the line's start for each brace would take minutes. */
    fun testALongLineOfManyBracesFoldsInLinearTime() {
        val braces = 20_000
        val source = "NewspeakNext\nclass M {} {\n  method run {\n    x: " + "{".repeat(braces) + "}".repeat(braces) +
            "\n  }\n  method size {\n    return 1\n  }\n}"
        val started = System.nanoTime()
        assertEquals(2, folds(source).size)
        val seconds = (System.nanoTime() - started) / 1e9
        assertTrue("took $seconds s", seconds < 20.0)
    }

    fun testCarriageReturnLineFeedsAreLineBreaks() {
        assertEquals(2, folds(oneLine.replace("\n", "\r\n")).size)
    }
}
