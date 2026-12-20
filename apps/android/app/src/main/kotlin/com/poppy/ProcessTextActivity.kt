package com.poppy

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.poppy.bridge.generated.MorphException
import com.poppy.capture.CapturedText
import com.poppy.capture.ProcessTextCaptureProvider
import com.poppy.capture.TextCaptureProvider
import com.poppy.storage.PackStorageException
import com.poppy.ui.MorphBottomSheet
import com.poppy.ui.MorphLookupUiState
import com.poppy.ui.PoppyTheme
import kotlinx.coroutines.Dispatchers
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
        super.onCreate(savedInstanceState)

        val captureProvider: TextCaptureProvider = ProcessTextCaptureProvider(intent)
        val captured: CapturedText? = captureProvider.capture()

        if (captured == null) {
            finish()
            return
        }

        val app = application as PoppyApplication

        setContent {
            PoppyTheme {
                var uiState by remember {
                    mutableStateOf<MorphLookupUiState>(MorphLookupUiState.Loading(captured.surface))
                }

                LaunchedEffect(captured) {
                    uiState = runAnalysis(app, captured)
                }

                MorphBottomSheet(
                    state = uiState,
                    onSelectParse = { index ->
                        val current = uiState
                        if (current is MorphLookupUiState.Loaded) {
                            uiState = current.copy(selectedParseIndex = index)
                        }
                    },
                    onDismiss = { finish() },
                )
            }
        }
    }

    private suspend fun runAnalysis(
        app: PoppyApplication,
        captured: CapturedText,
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
                        languageHint = null,
                        maxParses = 5u,
                    )
                } else {
                    engine.analyze(
                        surface = captured.surface,
                        languageHint = null,
                        maxParses = 5u,
                    )
                }
            }
            MorphLookupUiState.Loaded(response = response, selectedParseIndex = 0)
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
