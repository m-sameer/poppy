package com.poppy

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.ClassicalArticle
import com.poppy.bridge.generated.MorphException
import com.poppy.bridge.generated.Sarf
import com.poppy.capture.CapturedText
import com.poppy.storage.PackStorageException
import com.poppy.ui.DependencyArcs
import com.poppy.ui.ReadingState
import com.poppy.ui.selectToken
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Pages of the app. The popup only ever shows [READ]. */
enum class AppPage(val label: String) {
    READ("Read"),
    LANGUAGES("Languages"),
    GUIDE("Guide"),
    SETTINGS("Settings"),
}

enum class ReadingTab { WORD, SENTENCE }

/**
 * The current lookup and everything needed to draw it.
 *
 * Held by [PoppyApplication] and drawn by both the popup and the app, so moving
 * from one to the other repeats no work and changes nothing on screen
 * (`SPEC.md §8.2`). [scope] outlives both activities, so a lookup still running
 * at that moment finishes.
 */
class ReadingSession(
    private val app: PoppyApplication,
    private val scope: CoroutineScope,
) {
    var state by mutableStateOf<ReadingState>(ReadingState.Empty)
        private set
    var query by mutableStateOf("")
    var page by mutableStateOf(AppPage.READ)
    var tab by mutableStateOf(ReadingTab.WORD)
    var showSources by mutableStateOf(false)

    /** Title of the classical dictionary that is open; stays open from word to word. */
    var openArticle by mutableStateOf<String?>(null)
    var scroll by mutableIntStateOf(0)

    private var job: Job? = null

    fun lookUp(captured: CapturedText) {
        job?.cancel()
        query = captured.context ?: captured.surface
        page = AppPage.READ
        tab = ReadingTab.WORD
        showSources = false
        openArticle = null
        scroll = 0
        state = ReadingState.Loading(captured.surface)
        job = scope.launch {
            // The single word first, so the popup is useful at once; then the sentence.
            val word = analyzeWord(captured)
            state = word
            if (word is ReadingState.Loaded && !captured.context.isNullOrBlank()) {
                val withSentence = attachSentence(word, captured)
                // Keep a reading picked while the sentence was still loading. Otherwise
                // show the word as read in its sentence, exactly as tapping it would:
                // looked up alone, German "Die" can win as English "die".
                val picked = (state as? ReadingState.Loaded)?.selectedParseIndex ?: 0
                state = if (picked == 0) {
                    withSentence.selectToken(withSentence.selectedTokenIndex)
                } else {
                    withSentence.copy(selectedParseIndex = picked)
                }
            }
        }
    }

    fun selectParse(index: Int) {
        (state as? ReadingState.Loaded)?.let { state = it.copy(selectedParseIndex = index) }
    }

    fun selectToken(index: Int) {
        (state as? ReadingState.Loaded)?.let { state = it.selectToken(index) }
    }

    /** What the medieval dictionaries say about an Arabic [root]. */
    suspend fun classicalArticles(root: String): Result<List<ClassicalArticle>> =
        ask { it.classicalArticles(root) }

    /** Traditional morphology of an Arabic reading. */
    suspend fun sarf(parse: CandidateParse): Result<Sarf?> = ask { it.sarf(parse) }

    private suspend fun <T> ask(question: (MorphEngineBridge) -> T): Result<T> = try {
        val engine = app.getOrOpenEngine()
        Result.success(withContext(Dispatchers.Default) { question(engine) })
    } catch (e: MorphException) {
        Result.failure(e)
    } catch (e: PackStorageException) {
        Result.failure(e)
    }

    private suspend fun analyzeWord(captured: CapturedText): ReadingState = try {
        val settings = app.preferences.load()
        val engine = app.getOrOpenEngine()
        val response = withContext(Dispatchers.Default) {
            val context = captured.context
            if (context.isNullOrBlank()) {
                engine.analyze(captured.surface, settings.defaultLanguage, settings.maxParses.toUByte())
            } else {
                engine.analyzeWithContext(
                    surface = captured.surface,
                    contextSentence = context,
                    cursorUtf16Offset = null,
                    languageHint = settings.defaultLanguage,
                    maxParses = settings.maxParses.toUByte(),
                )
            }
        }
        ReadingState.Loaded(response)
    } catch (e: UnsatisfiedLinkError) {
        ReadingState.Error("Poppy can’t run on this device", e.message ?: "The analysis library did not load.")
    } catch (e: PackStorageException) {
        ReadingState.Error("The language files couldn’t be prepared", e.message ?: e.toString())
    } catch (e: MorphException.PackNotFound) {
        ReadingState.Error("No languages installed", "Open Poppy and choose Languages to add one.")
    } catch (e: MorphException) {
        ReadingState.Error("The lookup failed", e.message ?: e.toString())
    }

    /** Engine errors are shown in place of the sentence; the word stays (`AGENTS.md §6.3`). */
    private suspend fun attachSentence(
        word: ReadingState.Loaded,
        captured: CapturedText,
    ): ReadingState.Loaded {
        val context = captured.context ?: return word
        return try {
            val settings = app.preferences.load()
            val engine = app.getOrOpenEngine()
            val sentence = withContext(Dispatchers.Default) {
                engine.analyzeSentence(context, settings.defaultLanguage, settings.maxParses.toUByte())
            }
            word.copy(
                sentence = sentence,
                arcs = DependencyArcs.build(sentence.tokens, sentence.sentences),
                selectedTokenIndex = DependencyArcs.preselectedTokenIndex(sentence.tokens, captured.surface),
            )
        } catch (e: MorphException) {
            word.copy(sentenceError = e.message ?: e.toString())
        }
    }
}
