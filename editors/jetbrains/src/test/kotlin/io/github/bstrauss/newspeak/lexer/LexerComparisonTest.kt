package io.github.bstrauss.newspeak.lexer

import com.google.gson.JsonParser
import com.intellij.psi.TokenType
import io.github.bstrauss.newspeak.editor.NewspeakDocComments
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files
import java.nio.file.Path
import java.util.concurrent.TimeUnit
import kotlin.io.path.extension
import kotlin.io.path.isRegularFile

private data class ComparedToken(val kind: String, val start: Int, val end: Int)

/** A comment as both lexers give it: its kind (`Block` or `Line`), its span and its metadata bit. */
private data class ComparedComment(val kind: String, val start: Int, val end: Int, val metadata: Boolean)

/** What `dump-tokens` answers of one file: its tokens, its comments and how many diagnostics it has. */
private data class Dumped(val tokens: List<ComparedToken>, val comments: List<ComparedComment>, val diagnostics: Int)

/**
 * The Kotlin lexer against `ns-syntax`'s, over every module the repository
 * holds: every significant token must agree in kind and span, every comment
 * in kind, span and whether it is a metadata comment -- the Kotlin side's
 * [NewspeakDocComments.isMetadataText] against `ns-syntax`'s
 * `Metadata::read` -- and whitespace and comments must fill exactly the
 * gaps between the tokens. This is what keeps the second lexer honest
 * (`docs/design/editor-support.md`, "Why a Kotlin lexer").
 */
class LexerComparisonTest {
    private val repositoryRoot: Path = Path.of(System.getProperty("nsNext.repositoryRoot"))
    private val languageServer: Path = Path.of(System.getProperty("nsNext.languageServer"))

    private fun modules(): List<Path> {
        val files = mutableListOf<Path>()
        for (directory in MODULE_DIRECTORIES) {
            Files.walk(repositoryRoot.resolve(directory)).use { paths ->
                paths.filter { path -> path.isRegularFile() && path.extension == "ns" }.forEach { path -> files.add(path) }
            }
        }
        return files.sorted()
    }

    /**
     * `dump-tokens` for one batch of files, in a single process. Splitting into
     * batches is what keeps the whole run under Windows' command-line length
     * limit -- the repository holds more than 600 `.ns` files, well past the
     * couple of hundred a single command line can safely carry.
     */
    private fun rustTokensBatch(files: List<Path>): Map<String, Dumped> {
        val output = Files.createTempFile("dump-tokens", ".jsonl")
        try {
            val process = ProcessBuilder(listOf(languageServer.toString(), "dump-tokens") + files.map { file -> file.toString() })
                .redirectOutput(output.toFile())
                .redirectError(ProcessBuilder.Redirect.INHERIT)
                .start()
            assertTrue("dump-tokens finishes", process.waitFor(5, TimeUnit.MINUTES))
            assertEquals("dump-tokens exit status", 0, process.exitValue())
            return Files.readAllLines(output).associate { line ->
                val entry = JsonParser.parseString(line).asJsonObject
                val tokens = entry.getAsJsonArray("tokens").map { element ->
                    val token = element.asJsonObject
                    ComparedToken(token.get("kind").asString, token.get("start").asInt, token.get("end").asInt)
                }
                val comments = entry.getAsJsonArray("comments").map { element ->
                    val comment = element.asJsonObject
                    ComparedComment(
                        comment.get("kind").asString,
                        comment.get("start").asInt,
                        comment.get("end").asInt,
                        comment.get("metadata").asBoolean,
                    )
                }
                entry.get("file").asString to Dumped(tokens, comments, entry.get("diagnostics").asInt)
            }
        } finally {
            Files.deleteIfExists(output)
        }
    }

    private fun rustTokens(files: List<Path>): Map<String, Dumped> {
        val merged = mutableMapOf<String, Dumped>()
        for (batch in files.chunked(BATCH_SIZE)) {
            merged.putAll(rustTokensBatch(batch))
        }
        return merged
    }

    @Test
    fun theKotlinLexerAgreesWithNsSyntax() {
        val files = modules()
        assertTrue("found only ${files.size} modules", files.size > 200)
        val expected = rustTokens(files)
        for (file in files) {
            // Read exactly as the Rust lexer reads it: no line-ending conversion.
            val text = Files.readString(file)
            val (rustTokens, rustComments, diagnostics) = expected.getValue(file.toString())
            val lexer = NewspeakLexer()
            lexer.start(text, 0, text.length, 0)
            val significant = mutableListOf<ComparedToken>()
            val comments = mutableListOf<ComparedComment>()
            var badCharacters = 0
            var covered = 0
            while (true) {
                val type = lexer.tokenType ?: break
                assertEquals("$file: tokens are contiguous", covered, lexer.tokenStart)
                covered = lexer.tokenEnd
                val tokenText = text.substring(lexer.tokenStart, lexer.tokenEnd)
                when {
                    type == TokenType.WHITE_SPACE ->
                        assertTrue("$file: whitespace at ${lexer.tokenStart}", tokenText.all { character -> character in " \t\n\u000C\r" })
                    type == NewspeakTokenTypes.COMMENT -> {
                        assertTrue("$file: comment at ${lexer.tokenStart}", tokenText.startsWith("(*"))
                        comments.add(
                            ComparedComment("Block", lexer.tokenStart, lexer.tokenEnd, NewspeakDocComments.isMetadataText(tokenText)),
                        )
                    }
                    type == NewspeakTokenTypes.LINE_COMMENT -> {
                        assertTrue("$file: line comment at ${lexer.tokenStart}", tokenText.startsWith("///") && '\n' !in tokenText && '\r' !in tokenText)
                        comments.add(ComparedComment("Line", lexer.tokenStart, lexer.tokenEnd, false))
                    }
                    type == TokenType.BAD_CHARACTER -> badCharacters += 1
                    else -> significant.add(ComparedToken((type as NewspeakTokenType).rustKind!!, lexer.tokenStart, lexer.tokenEnd))
                }
                lexer.advance()
            }
            assertEquals("$file: the whole text is covered", text.length, covered)
            assertEquals("$file", rustTokens, significant)
            assertEquals("$file: comments", rustComments, comments)
            if (diagnostics == 0) {
                assertEquals("$file: no bad character where ns-syntax reports nothing", 0, badCharacters)
            }
        }
    }

    companion object {
        /** Files per `dump-tokens` invocation; see [rustTokens]. */
        private const val BATCH_SIZE = 100

        /**
         * Every directory of the repository's own Newspeak sources, walked for
         * `.ns` files, and the texts no source has: the formal model's lexical
         * fixtures -- near ties and every lexical refusal -- and the generated
         * texts the formal model's gate writes and checks current, random
         * sequences of tokens with their near misses and every text of up to
         * three characters over a reduced alphabet
         * (`docs/design/formal-model.md`, "The differential run"). The build
         * declares the same `.ns` files as the test's inputs
         * (`build.gradle.kts`), so a change to any of them reruns it.
         */
        private val MODULE_DIRECTORIES = listOf(
            "corpus/modules",
            "goldens",
            "crates/ns-runtime/core-library",
            "benchmarks",
            "formal-model/fixtures/lexical",
            "editors/jetbrains/src/test/resources/generated-lexer-inputs",
        )
    }
}
