package com.poppy

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.poppy.bridge.generated.MorphException
import com.poppy.capture.CapturedText
import com.poppy.capture.ProcessTextCaptureProvider
import com.poppy.capture.TextCaptureProvider
import com.poppy.settings.PoppySettings
import com.poppy.storage.PackStorageException
import com.poppy.ui.DependencyArcs
import com.poppy.ui.MorphBottomSheet
import com.poppy.ui.MorphLookupUiState
import com.poppy.ui.PoppyTheme
import com.poppy.ui.selectToken
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Zero-permission `ACTION_PROCESS_TEXT` entry point (`SPEC.md §8.2`).
 *
 * Uses `@style/Theme.Poppy.Translucent` so the underlying app remains visible behind the
 * Jetpack Compose `ModalBottomSheet`, executes `MorphEngineBridge` on `Dispatchers.Default`,
 * and calls `finish()` immediately on dismissal.
 */
class ProcessTextActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        // Phase 5.1: edge-to-edge so the sheet background extends behind the
        // navigation/gesture bar; content keeps navigationBarsPadding() so
        // controls stay above the gesture pill. The translucent theme keeps
        // the underlying app visible behind the sheet scrim.
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        val captureProvider: TextCaptureProvider = ProcessTextCaptureProvider(intent)
        val captured: CapturedText? = captureProvider.capture()

        if (captured == null) {
            finish()
            return
        }

        val app = application as PoppyApplication
        val settings = app.preferences.load()

        setContent {
            PoppyTheme {
                var uiState by remember {
                    mutableStateOf<MorphLookupUiState>(MorphLookupUiState.Loading(captured.surface))
                }
                var showSheet by remember {
                    mutableStateOf(settings.popupDelayMs == 0)
                }

                LaunchedEffect(captured) {
                    launch {
                        // Phase 1: single-word result first (sheet is useful
                        // immediately); phase 2 attaches the sentence ribbon +
                        // dependency arcs for multi-word selections
                        // (`SPEC.md §8.4`).
                        val phase1 = runAnalysis(app, captured, settings)
                        if (!isFinishing) {
                            uiState = phase1
                        }
                        if (phase1 is MorphLookupUiState.Loaded && !captured.context.isNullOrBlank()) {
                            val phase2 = attachSentenceRibbon(app, phase1, captured, settings)
                            if (!isFinishing) {
                                uiState = phase2
                            }
                        }
                    }
                    if (settings.popupDelayMs > 0) {
                        delay(settings.popupDelayMs.toLong())
                        showSheet = true
                    }
                }

                if (showSheet) {
                    MorphBottomSheet(
                        state = uiState,
                        onSelectParse = { index ->
                            val current = uiState
                            if (current is MorphLookupUiState.Loaded) {
                                uiState = current.copy(selectedParseIndex = index)
                            }
                        },
                        onSelectToken = { index ->
                            val current = uiState
                            if (current is MorphLookupUiState.Loaded) {
                                uiState = current.selectToken(index)
                            }
                        },
                        onDismiss = { finish() },
                        showUniMorphTags = settings.showUniMorphTags,
                        showLatency = settings.showLatency,
                    )
                }
            }
        }
    }

    /**
     * Phase 2: runs `analyzeSentence` over the surrounding context and attaches
     * the ribbon + dependency arcs to an already-loaded single-word result
     * (`SPEC.md §8.4`). Typed engine errors surface in `sentenceError`
     * rather than being swallowed (`AGENTS.md §6.3`); the single-word result
     * stays visible either way.
     */
    private suspend fun attachSentenceRibbon(
        app: PoppyApplication,
        state: MorphLookupUiState.Loaded,
        captured: CapturedText,
        settings: PoppySettings,
    ): MorphLookupUiState.Loaded {
        val context = captured.context ?: return state
        return try {
            val engine = app.getOrOpenEngine()
            val sentence = withContext(Dispatchers.Default) {
                engine.analyzeSentence(
                    text = context,
                    languageHint = settings.defaultLanguage,
                    maxParsesPerToken = settings.maxParses.toUByte(),
                )
            }
            state.copy(
                sentence = sentence,
                arcs = DependencyArcs.build(sentence.tokens, sentence.sentences),
                selectedTokenIndex = DependencyArcs.preselectedTokenIndex(
                    sentence.tokens,
                    captured.surface,
                ),
            )
        } catch (e: MorphException) {
            state.copy(sentenceError = e.message ?: e.toString())
        }
    }

    private suspend fun runAnalysis(
        app: PoppyApplication,
        captured: CapturedText,
        settings: PoppySettings,
    ): MorphLookupUiState {
        return try {
            val engine = app.getOrOpenEngine()
            val response = withContext(Dispatchers.Default) {
                val context = captured.context
                if (!context.isNullOrBlank()) {
                    engine.analyzeWithContext(
                        surface = captured.surface,
                        contextSentence = context,
                        cursorUtf16Offset = null,
                        languageHint = settings.defaultLanguage,
                        maxParses = settings.maxParses.toUByte(),
                    )
                } else {
                    engine.analyze(
                        surface = captured.surface,
                        languageHint = settings.defaultLanguage,
                        maxParses = settings.maxParses.toUByte(),
                    )
                }
            }
            MorphLookupUiState.Loaded(response = response, selectedParseIndex = 0)
        } catch (e: UnsatisfiedLinkError) {
            MorphLookupUiState.Error(
                title = "Native engine unavailable",
                detail = e.message ?: "Unable to load libmorph_uniffi on this device.",
            )
        } catch (e: PackStorageException) {
            MorphLookupUiState.Error(
                title = "Pack storage error",
                detail = e.message ?: "Unable to prepare offline language packs.",
            )
        } catch (e: MorphException.PackNotFound) {
            MorphLookupUiState.Error(
                title = "No language packs installed",
                detail = "Open Poppy to import offline language packs (.poppypack / .zip) into ${app.packStorage.packsRootDir.absolutePath}.",
            )
        } catch (e: MorphException) {
            MorphLookupUiState.Error(
                title = "Morphological engine error",
                detail = e.message ?: e.toString(),
            )
        } catch (e: Exception) {
            MorphLookupUiState.Error(
                title = "Lookup failed",
                detail = e.message ?: e::class.java.simpleName,
            )
        }
    }
}
