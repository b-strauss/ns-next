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

/** What `dump-tokens` answers of one file: its dialect, its tokens, its comments and how many diagnostics it has. */
private data class Dumped(
    val dialect: String,
    val tokens: List<ComparedToken>,
    val comments: List<ComparedComment>,
    val diagnostics: Int,
)

/**
 * The Kotlin lexer against `ns-syntax`'s, over every module the repository
 * holds: the dialect read before the first token must agree, every
 * significant token in kind and span, every comment
 * in kind, span and whether it is a metadata comment -- the Kotlin side's
 * [NewspeakDocComments.isMetadataText] against `ns-syntax`'s
 * `Metadata::read` -- and whitespace and comments must fill exactly the
 * gaps between the tokens. This is what keeps the second lexer honest
 * (`docs/design/editor-support.md`, "Why a Kotlin lexer").
 */
class LexerComparisonTest {
    private val repositoryRoot: Path = Path.of(System.getProperty("nsNext.repositoryRoot"))
    private val languageServer: Path = Path.of(System.getProperty("nsNext.languageServer"))

    /**
     * The generated texts the formal model's gate writes, named by the
     * system property `nsNext.generatedLexerTexts`, which the build sets
     * from the variable `NS_NEXT_GENERATED_LEXER_TEXTS` and declares as an
     * input; absent, the test compares the repository's sources and the
     * fixtures alone.
     */
    private val generatedTexts: Path? = System.getProperty("nsNext.generatedLexerTexts")?.let { path -> Path.of(path) }

    /**
     * The generated programs the same gate writes beside the texts, named
     * by the system property `nsNext.generatedSyntaxPrograms`, which the
     * build sets from the variable `NS_NEXT_GENERATED_SYNTAX_PROGRAMS`;
     * compared as the generated texts are.
     */
    private val generatedPrograms: Path? =
        System.getProperty("nsNext.generatedSyntaxPrograms")?.let { path -> Path.of(path) }

    private fun filesUnder(directory: Path): List<Path> =
        Files.walk(directory).use { paths ->
            paths.filter { path -> path.isRegularFile() && path.extension == "ns" }.toList()
        }

    private fun modules(): List<Path> =
        MODULE_DIRECTORIES.flatMap { directory -> filesUnder(repositoryRoot.resolve(directory)) }.sorted()

    /**
     * `files` in batches whose names span at most [BATCH_CHARACTERS]
     * characters, so that each `dump-tokens` command line stays under
     * Windows' length limit, however long the paths are.
     */
    private fun batches(files: List<Path>): List<List<Path>> {
        val batches = mutableListOf<List<Path>>()
        var current = mutableListOf<Path>()
        var characters = 0
        for (file in files) {
            val length = file.toString().length + 1
            if (current.isNotEmpty() && characters + length > BATCH_CHARACTERS) {
                batches.add(current)
                current = mutableListOf()
                characters = 0
            }
            current.add(file)
            characters += length
        }
        if (current.isNotEmpty()) batches.add(current)
        return batches
    }

    /** `dump-tokens` for one batch of files, in a single process ([batches]). */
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
                entry.get("file").asString to
                    Dumped(entry.get("dialect").asString, tokens, comments, entry.get("diagnostics").asInt)
            }
        } finally {
            Files.deleteIfExists(output)
        }
    }

    @Test
    fun theKotlinLexerAgreesWithNsSyntax() {
        val files = modules()
        assertTrue("found only ${files.size} modules", files.size > 200)
        compare(files)
    }

    /**
     * The generated texts, when the gate names them: compared batch by
     * batch, as many batches at a time as the machine has threads, so that
     * the hundreds of thousands of texts neither wait on one `dump-tokens`
     * after another nor stay in memory at once.
     */
    @Test
    fun theKotlinLexerAgreesWithNsSyntaxOnTheGeneratedTexts() {
        val directory = generatedTexts ?: return
        compareGenerated(directory, "generated texts")
    }

    /** The generated programs, when the gate names them, compared as the generated texts are. */
    @Test
    fun theKotlinLexerAgreesWithNsSyntaxOnTheGeneratedPrograms() {
        val directory = generatedPrograms ?: return
        compareGenerated(directory, "generated programs")
    }

    private fun compareGenerated(directory: Path, what: String) {
        val files = filesUnder(directory).sorted()
        assertTrue("found no $what under $directory", files.isNotEmpty())
        batches(files).parallelStream().forEach { batch -> compareBatch(batch, rustTokensBatch(batch)) }
        println("compared ${files.size} $what")
    }

    /** Every file of `files` lexed by both lexers and compared, one `dump-tokens` a batch. */
    private fun compare(files: List<Path>) {
        for (batch in batches(files)) {
            compareBatch(batch, rustTokensBatch(batch))
        }
    }

    private fun compareBatch(files: List<Path>, expected: Map<String, Dumped>) {
        for (file in files) {
            // Read exactly as the Rust lexer reads it: no line-ending conversion.
            val text = Files.readString(file)
            val (rustDialect, rustTokens, rustComments, diagnostics) = expected.getValue(file.toString())
            val lexer = NewspeakLexer()
            lexer.start(text, 0, text.length, 0)
            assertEquals("$file: dialect", rustDialect, lexer.dialect.languageId)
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
        /** The characters of file names one `dump-tokens` takes; see [batches]. */
        private const val BATCH_CHARACTERS = 28_000

        /**
         * Every directory of the repository's own Newspeak sources, walked for
         * `.ns` files, and the texts no source has: the formal model's lexical
         * fixtures -- near ties and every lexical refusal -- and its syntax
         * fixtures -- a refusal under every rule of the grammar and code
         * bodies in both dialects (`docs/design/formal-model.md`, "The
         * differential run"). The build
         * declares the same `.ns` files as the test's inputs
         * (`build.gradle.kts`), so a change to any of them reruns it.
         */
        private val MODULE_DIRECTORIES = listOf(
            "corpus/modules",
            "goldens",
            "crates/ns-runtime/core-library",
            "benchmarks",
            "formal-model/fixtures/lexical",
            "formal-model/fixtures/syntax",
        )
    }
}
