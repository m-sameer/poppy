package com.poppy

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.ClassicalArticle
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.MorphException
import com.poppy.bridge.generated.Sarf
import com.poppy.capture.CapturedText
import com.poppy.services.AndroidModelBundle
import com.poppy.services.ArabertDpResolution
import com.poppy.services.ByokMeaningResult
import com.poppy.services.ByokProvider
import com.poppy.services.OnDeviceMeaningResult
import com.poppy.services.SentenceTranslationResult
import com.poppy.storage.PackStorageException
import com.poppy.ui.ArabicFontChoice
import com.poppy.ui.DependencyArcs
import com.poppy.ui.ReadingState
import com.poppy.ui.TashkeelMode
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

    /** Arabic DP ambiguity resolutions (arXiv:2610.02529). */
    var dpResolutions by mutableStateOf<List<ArabertDpResolution>>(emptyList())
        private set
    var dpAppliedToTreeCount by mutableIntStateOf(0)
        private set
    var pipelineStatusBadge by mutableStateOf<String?>(null)
        private set

    /** On-device ML Kit sentence translation state. */
    var translationResult by mutableStateOf<SentenceTranslationResult?>(null)
        private set
    var translationError by mutableStateOf<String?>(null)
        private set
    var isTranslating by mutableStateOf(false)
        private set

    /** On-device context-aware word meaning state (`multilingual-e5-small` int8 ONNX). */
    var onDeviceMeaningResult by mutableStateOf<OnDeviceMeaningResult?>(null)
        private set
    var onDeviceMeaningError by mutableStateOf<String?>(null)
        private set
    var isComputingLocalMeaning by mutableStateOf(false)
        private set

    /** BYOK context-aware word meaning state. */
    var byokResult by mutableStateOf<ByokMeaningResult?>(null)
        private set
    var byokError by mutableStateOf<String?>(null)
        private set
    var isFetchingByok by mutableStateOf(false)
        private set

    /** Bayan 4-ONNX Arabic TTS state. */
    var bayanSpeaking by mutableStateOf(false)
        private set
    var bayanError by mutableStateOf<String?>(null)
        private set
    var bayanLastVowelled by mutableStateOf<String?>(null)
        private set

    /** Offline Android system TTS state for German / Persian. */
    var nativeTtsSpeaking by mutableStateOf(false)
        private set

    /** Persisted Plain ↔ Leipzig/UD grammatical label preference. */
    var useLeipzigLabels by mutableStateOf(app.preferences.load().useLeipzigLabels)
        private set

    fun toggleLeipzigLabels() {
        val next = !useLeipzigLabels
        useLeipzigLabels = next
        val cur = app.preferences.load()
        app.preferences.save(cur.copy(useLeipzigLabels = next))
    }

    fun dismissTranslationError() { translationError = null }
    fun dismissBayanError() { bayanError = null }
    fun dismissOnDeviceMeaningError() { onDeviceMeaningError = null }
    fun dismissByokError() { byokError = null }

    /** On-demand ONNX model download state (shared across Reading + Settings). */
    var modelDownloadStatus by mutableStateOf<Map<AndroidModelBundle, String>>(emptyMap())
        private set
    var modelDownloadErrors by mutableStateOf<Map<AndroidModelBundle, String>>(emptyMap())
        private set
    var modelInstallRevision by mutableIntStateOf(0)
        private set

    private var job: Job? = null

    fun isModelInstalled(bundle: AndroidModelBundle): Boolean {
        // Touch revision so Compose observes installs/deletions.
        @Suppress("UNUSED_VARIABLE")
        val rev = modelInstallRevision
        return app.modelManager.isInstalled(bundle)
    }

    fun downloadModel(bundle: AndroidModelBundle) {
        if (modelDownloadStatus.containsKey(bundle)) return
        modelDownloadErrors = modelDownloadErrors - bundle
        modelDownloadStatus = modelDownloadStatus + (bundle to "Starting…")
        scope.launch {
            try {
                app.modelManager.download(bundle) { status ->
                    scope.launch {
                        modelDownloadStatus = modelDownloadStatus + (bundle to status)
                    }
                }
                modelDownloadStatus = modelDownloadStatus - bundle
                modelInstallRevision += 1
                // Re-score DP ambiguities if AraBERT just finished downloading.
                if (bundle == AndroidModelBundle.ARABERT_DP) {
                    val loaded = state as? ReadingState.Loaded
                    val sent = loaded?.sentence
                    if (sent != null && sent.ambiguityCandidates.isNotEmpty()) {
                        dpResolutions = withContext(Dispatchers.Default) {
                            app.arabertDp.resolve(sent.text, sent.ambiguityCandidates)
                        }
                    }
                }
            } catch (e: Exception) {
                modelDownloadStatus = modelDownloadStatus - bundle
                modelDownloadErrors = modelDownloadErrors + (bundle to (e.message ?: e.toString()))
            }
        }
    }

    fun deleteModel(bundle: AndroidModelBundle) {
        app.modelManager.delete(bundle)
        modelInstallRevision += 1
    }

    fun setArabicTypography(font: ArabicFontChoice, mode: TashkeelMode) {
        val cur = app.preferences.load()
        app.preferences.save(cur.copy(arabicFontChoice = font, tashkeelMode = mode))
    }

    fun lookUp(captured: CapturedText) {
        job?.cancel()
        query = captured.context ?: captured.surface
        page = AppPage.READ
        tab = ReadingTab.WORD
        showSources = false
        openArticle = null
        scroll = 0
        dpResolutions = emptyList()
        dpAppliedToTreeCount = 0
        pipelineStatusBadge = null
        translationResult = null
        translationError = null
        isTranslating = false
        byokResult = null
        byokError = null
        isFetchingByok = false
        onDeviceMeaningResult = null
        onDeviceMeaningError = null
        isComputingLocalMeaning = false
        bayanError = null
        bayanLastVowelled = null
        state = ReadingState.Loading(captured.surface)
        job = scope.launch {
            // The single word first, so the popup is useful at once; then the sentence.
            val word = analyzeWord(captured)
            state = word
            if (word is ReadingState.Loaded) {
                val settings = app.preferences.load()
                if (settings.autoFetchByok) {
                    val ready = when (settings.byokProvider) {
                        ByokProvider.ON_DEVICE_SLM -> app.modelManager.isInstalled(AndroidModelBundle.LOCAL_SLM)
                        ByokProvider.CUSTOM -> true
                        else -> app.byokKeyStore.loadKey(settings.byokProvider).isNotEmpty()
                    }
                    if (ready) fetchByokMeaning()
                }
            }
            if (word is ReadingState.Loaded && !captured.context.isNullOrBlank()) {
                val withSentence = attachSentence(word, captured)
                // Keep a reading picked while the sentence was still loading. Otherwise
                // show the word as read in its sentence, exactly as tapping it would.
                val picked = (state as? ReadingState.Loaded)?.selectedParseIndex ?: 0
                state = if (picked == 0) {
                    withSentence.selectToken(withSentence.selectedTokenIndex)
                } else {
                    withSentence.copy(selectedParseIndex = picked)
                }
                val sent = withSentence.sentence
                if (sent != null && sent.dominantLanguage == Language.DE) {
                    val reconciled = com.poppy.services.ArabicNeuroSymbolicPipeline
                        .reconcileGermanParsesWithTree(sent.tokens, withSentence.arcs)
                    val cur = state as? ReadingState.Loaded
                    if (cur != null && cur.sentence?.text == sent.text) {
                        val updated = cur.copy(sentence = sent.copy(tokens = reconciled))
                        state = if (cur.selectedParseIndex == 0) {
                            updated.selectToken(cur.selectedTokenIndex)
                        } else {
                            updated
                        }
                    }
                } else if (sent != null && sent.dominantLanguage == Language.AR) {
                    val output = withContext(Dispatchers.Default) {
                        app.arabicPipeline.run(sent, withSentence.arcs, overrideResolutions = null)
                    }
                    if ((state as? ReadingState.Loaded)?.sentence?.text == sent.text) {
                        val cur = state as ReadingState.Loaded
                        dpResolutions = output.dpResolutions
                        dpAppliedToTreeCount = output.dpAppliedCount
                        pipelineStatusBadge = output.statusBadge
                        val updated = cur.copy(sentence = output.sentence, arcs = output.arcs)
                        state = if (cur.selectedParseIndex == 0) {
                            updated.selectToken(cur.selectedTokenIndex)
                        } else {
                            updated
                        }
                    }
                }
            }
        }
    }

    fun overrideDpAttachment(index: Int, preferN1: Boolean) {
        if (index !in dpResolutions.indices) return
        val cur = dpResolutions[index]
        val next = dpResolutions.toMutableList()
        next[index] = cur.copy(
            probN1 = if (preferN1) maxOf(cur.probN1, 0.99f) else minOf(cur.probN1, 0.01f),
            probN2 = if (preferN1) minOf(cur.probN2, 0.01f) else maxOf(cur.probN2, 0.99f),
        )
        dpResolutions = next
        val loaded = state as? ReadingState.Loaded ?: return
        val sent = loaded.sentence ?: return
        scope.launch {
            val output = withContext(Dispatchers.Default) {
                app.arabicPipeline.run(sent, loaded.arcs, overrideResolutions = next)
            }
            if ((state as? ReadingState.Loaded)?.sentence?.text == sent.text) {
                val now = state as ReadingState.Loaded
                dpAppliedToTreeCount = output.dpAppliedCount
                pipelineStatusBadge = output.statusBadge
                state = now.copy(sentence = output.sentence, arcs = output.arcs)
            }
        }
    }

    fun selectParse(index: Int) {
        (state as? ReadingState.Loaded)?.let { state = it.copy(selectedParseIndex = index) }
    }

    fun selectToken(index: Int) {
        byokResult = null
        byokError = null
        onDeviceMeaningResult = null
        onDeviceMeaningError = null
        (state as? ReadingState.Loaded)?.let { state = it.selectToken(index) }
    }

    fun speakWithBayan() {
        val loaded = state as? ReadingState.Loaded ?: return
        if (!app.modelManager.isInstalled(AndroidModelBundle.BAYAN_TTS)) {
            bayanError = "Bayan Arabic TTS models (~212 MB) are not downloaded yet."
            return
        }
        val settings = app.preferences.load()
        val text = loaded.sentence?.text?.takeIf { it.isNotBlank() } ?: loaded.response.querySurface
        val poppyVoc = if (loaded.sentence == null) loaded.response.parses.firstOrNull()?.vocalized else null
        bayanError = null
        bayanSpeaking = true
        scope.launch {
            try {
                val spoken = withContext(Dispatchers.Default) {
                    app.bayanTts.speak(text, poppyVoc, settings.bayanVoice)
                }
                bayanLastVowelled = spoken
                bayanSpeaking = false
            } catch (e: Exception) {
                bayanError = e.message ?: e.toString()
                bayanSpeaking = false
            }
        }
    }

    fun stopBayan() {
        app.bayanTts.stop()
        bayanSpeaking = false
    }

    fun speakWithNativeTts() {
        val loaded = state as? ReadingState.Loaded ?: return
        val lang = activeLanguage(loaded)
        val text = loaded.sentence?.text?.takeIf { it.isNotBlank() } ?: loaded.response.querySurface
        nativeTtsSpeaking = true
        app.nativeTts.speak(text, lang) {
            scope.launch { nativeTtsSpeaking = false }
        }
    }

    fun stopNativeTts() {
        app.nativeTts.stop()
        nativeTtsSpeaking = false
    }

    fun translateSentence() {
        val loaded = state as? ReadingState.Loaded ?: return
        val lang = activeLanguage(loaded)
        val text = loaded.sentence?.text?.takeIf { it.isNotBlank() } ?: loaded.response.querySurface
        isTranslating = true
        translationError = null
        scope.launch {
            try {
                val res = app.onDeviceTranslation.translate(text, lang)
                translationResult = res
                isTranslating = false
            } catch (e: Exception) {
                translationError = e.message ?: e.toString()
                isTranslating = false
            }
        }
    }

    fun computeOnDeviceMeaning() {
        val loaded = state as? ReadingState.Loaded ?: return
        if (!app.modelManager.isInstalled(AndroidModelBundle.CONTEXT_MEANING)) {
            onDeviceMeaningError = "Download the On-Device Context Meaning model (~129 MB) to rank senses offline."
            return
        }
        val word = loaded.response.querySurface
        val baseSentence = loaded.sentence?.text?.takeIf { it.isNotBlank() } ?: word
        val syntaxHint = loaded.sentence?.let {
            com.poppy.services.ArabicNeuroSymbolicPipeline.syntacticContextHint(
                loaded.selectedTokenIndex, it.tokens, loaded.arcs,
            )
        }
        val sentence = if (syntaxHint != null) "$baseSentence [$syntaxHint]" else baseSentence
        val parses = loaded.response.parses
        isComputingLocalMeaning = true
        onDeviceMeaningError = null
        scope.launch {
            try {
                val res = withContext(Dispatchers.Default) {
                    app.onDeviceMeaning.disambiguate(word, sentence, parses)
                }
                onDeviceMeaningResult = res
                if (res.recommendedReading.isNotBlank()) {
                    applySemanticReadingFeedback(res.recommendedReading)
                }
                isComputingLocalMeaning = false
            } catch (e: Exception) {
                onDeviceMeaningError = e.message ?: e.toString()
                isComputingLocalMeaning = false
            }
        }
    }

    fun fetchByokMeaning() {
        val loaded = state as? ReadingState.Loaded ?: return
        val lang = activeLanguage(loaded)
        val settings = app.preferences.load()
        val word = loaded.response.querySurface
        val baseSentence = loaded.sentence?.text?.takeIf { it.isNotBlank() } ?: word
        val syntaxHint = loaded.sentence?.let {
            com.poppy.services.ArabicNeuroSymbolicPipeline.syntacticContextHint(
                loaded.selectedTokenIndex, it.tokens, loaded.arcs,
            )
        }
        val sentence = if (syntaxHint != null) "$baseSentence\n($syntaxHint)" else baseSentence
        isFetchingByok = true
        byokError = null
        scope.launch {
            try {
                val res = if (settings.byokProvider == ByokProvider.ON_DEVICE_SLM) {
                    app.onDeviceSlm.explainInContext(
                        word = word,
                        sentence = sentence,
                        language = lang,
                        parses = loaded.response.parses,
                    )
                } else {
                    val apiKey = app.byokKeyStore.loadKey(settings.byokProvider)
                    app.byokMeaning.explainInContext(
                        word = word,
                        sentence = sentence,
                        language = lang,
                        parses = loaded.response.parses,
                        provider = settings.byokProvider,
                        model = settings.byokModel,
                        customEndpoint = settings.byokCustomEndpoint,
                        apiKey = apiKey,
                    )
                }
                byokResult = res
                res.recommendedReading?.takeIf { it.isNotBlank() }?.let {
                    applySemanticReadingFeedback(it)
                }
                isFetchingByok = false
            } catch (e: Exception) {
                byokError = e.message ?: e.toString()
                isFetchingByok = false
            }
        }
    }

    /**
     * Semantic homograph feedback: when E5-Small / Local SLM / BYOK recommends a specific
     * reading, promote that parse and update the token's vocalization in the sentence ribbon.
     */
    private fun applySemanticReadingFeedback(recommended: String) {
        val cur = state as? ReadingState.Loaded ?: return
        val sent = cur.sentence ?: return
        if (cur.selectedTokenIndex !in sent.tokens.indices) return
        val (updatedTok, matchedIdx) = com.poppy.services.ArabicNeuroSymbolicPipeline.applyRecommendedReading(
            recommended,
            sent.tokens[cur.selectedTokenIndex],
        )
        val mut = sent.tokens.toMutableList()
        mut[cur.selectedTokenIndex] = updatedTok
        val newSent = sent.copy(tokens = mut)
        val newParseIdx = if (matchedIdx != null && matchedIdx < updatedTok.parses.size) {
            matchedIdx
        } else {
            cur.selectedParseIndex
        }
        state = cur.copy(
            sentence = newSent,
            selectedParseIndex = newParseIdx,
        )
    }

    private fun activeLanguage(loaded: ReadingState.Loaded): Language =
        loaded.sentence?.dominantLanguage
            ?: loaded.response.parses.getOrNull(loaded.selectedParseIndex)?.language
            ?: loaded.response.languageCandidates.firstOrNull()?.language
            ?: Language.DE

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
