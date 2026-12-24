package com.poppy

import android.app.ActivityOptions
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.BottomSheetScaffold
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SheetState
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetScaffoldState
import androidx.compose.material3.rememberStandardBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.poppy.capture.ProcessTextCaptureProvider
import com.poppy.ui.PoppyShell
import com.poppy.ui.PoppyTheme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/**
 * The popup behind "Poppy" in Android's text-selection menu (`SPEC.md §8.2`).
 *
 * It draws the app's own window in a sheet over the reader's app. Swiped to the
 * top, the sheet is the app window exactly, and [MainActivity] takes over without
 * animation from the same [ReadingSession].
 */
class ProcessTextActivity : ComponentActivity() {
    private var handedOver = false

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val captured = ProcessTextCaptureProvider(intent).capture()
        if (captured == null) {
            finish()
            return
        }
        val app = application as PoppyApplication
        val settings = app.preferences.load()
        if (savedInstanceState == null) app.session.lookUp(captured)

        setContent {
            PoppyTheme {
                PopupSheet(
                    session = app.session,
                    showCodes = settings.showUniMorphTags,
                    delayMs = settings.popupDelayMs,
                    onOpenApp = ::openApp,
                    onDismissed = ::finish,
                )
            }
        }
    }

    private fun openApp() {
        if (handedOver) return
        handedOver = true
        startActivity(
            Intent(this, MainActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_CLEAR_TOP or
                    Intent.FLAG_ACTIVITY_SINGLE_TOP or
                    Intent.FLAG_ACTIVITY_NO_ANIMATION,
            ),
            ActivityOptions.makeCustomAnimation(this, 0, 0).toBundle(),
        )
        // Not finished here: that would uncover the reader's app before MainActivity
        // has drawn. onStop runs once MainActivity covers this window.
    }

    override fun onStop() {
        super.onStop()
        if (handedOver) finish()
    }
}

private val SheetCorner = 24.dp
private const val POPUP_SHARE = 0.6f
private const val SCRIM_ALPHA = 0.4f

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PopupSheet(
    session: ReadingSession,
    showCodes: Boolean,
    delayMs: Int,
    onOpenApp: () -> Unit,
    onDismissed: () -> Unit,
) {
    val sheet = rememberStandardBottomSheetState(SheetValue.Hidden, skipHiddenState = false)
    val scope = rememberCoroutineScope()
    var fingerDown by remember { mutableStateOf(false) }
    var closing by remember { mutableStateOf(false) }
    val close: () -> Unit = {
        closing = true
        scope.launch { sheet.hide() }
    }
    BackHandler(onBack = close)

    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                awaitEachGesture {
                    do {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        fingerDown = event.changes.any { it.pressed }
                    } while (fingerDown)
                }
            },
    ) {
        val height = constraints.maxHeight.toFloat()
        val peek: Dp = maxHeight * POPUP_SHARE
        val peekPx = with(LocalDensity.current) { peek.toPx() }
        val openness = {
            ((height - peekPx - sheet.offsetOr(height)) / (height - peekPx)).coerceIn(0f, 1f)
        }

        LaunchedEffect(sheet) {
            if (delayMs > 0) delay(delayMs.toLong())
            // A finger that catches the sheet on its way up interrupts the opening. Until
            // it has arrived once it still counts as hidden, so finish opening it.
            while (sheet.currentValue == SheetValue.Hidden && !closing) {
                try {
                    sheet.partialExpand()
                } catch (_: CancellationException) {
                    currentCoroutineContext().ensureActive()
                }
                snapshotFlow { fingerDown }.first { !it }
                // Let a released swipe settle before deciding whether it arrived.
                snapshotFlow { sheet.isMoving() }.first { !it }
            }
            snapshotFlow { sheet.currentValue }.first { it == SheetValue.Hidden }
            onDismissed()
        }
        LaunchedEffect(sheet) {
            // Wait for the finger to lift: a drag cannot move to another window.
            snapshotFlow { sheet.offsetOr(height) < 0.5f && !fingerDown }.filter { it }.first()
            onOpenApp()
        }

        BottomSheetScaffold(
            scaffoldState = rememberBottomSheetScaffoldState(sheet),
            sheetPeekHeight = peek,
            sheetMaxWidth = Dp.Unspecified,
            sheetShape = RectangleShape,
            sheetContainerColor = Color.Transparent,
            sheetContentColor = MaterialTheme.colorScheme.onSurface,
            sheetShadowElevation = 0.dp,
            sheetDragHandle = null,
            containerColor = Color.Transparent,
            sheetContent = {
                Box(
                    Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            val corner = SheetCorner.toPx() * (1f - openness())
                            shape = RoundedCornerShape(topStart = corner, topEnd = corner)
                            clip = true
                        },
                ) {
                    PoppyShell(
                        session = session,
                        showCodes = showCodes,
                        openness = openness,
                        onPage = { page ->
                            session.page = page
                            onOpenApp()
                        },
                    )
                }
            },
        ) {
            Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        val shown = (height - sheet.offsetOr(height)) / peekPx
                        alpha = SCRIM_ALPHA * shown.coerceIn(0f, 1f)
                    }
                    .background(MaterialTheme.colorScheme.scrim)
                    .pointerInput(Unit) {
                        // A swipe counts as a tap here. One begun while the sheet is
                        // still rising is meant for the sheet, so it must not close it.
                        var openAtPress = false
                        detectTapGestures(
                            onPress = { openAtPress = sheet.currentValue != SheetValue.Hidden },
                            onTap = { if (openAtPress) close() },
                        )
                    },
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
private fun SheetState.isMoving(): Boolean = currentValue != targetValue

/** Distance of the sheet from the top, or [default] before its first layout. */
@OptIn(ExperimentalMaterial3Api::class)
private fun SheetState.offsetOr(default: Float): Float = try {
    requireOffset()
} catch (_: IllegalStateException) {
    default
}
