package com.poppy.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import com.poppy.AppPage
import com.poppy.R
import com.poppy.ReadingSession
import com.poppy.capture.SelectionTrimmer
import kotlin.math.roundToInt

private val HandleHeight = 28.dp
private val SearchHeight = 72.dp

/**
 * The whole app window. The popup draws this same window lower on the screen:
 * [openness] runs from 0 (popup: a drag handle on top) to 1 (app: status bar
 * space and search field on top). At 1 both are pixel for pixel the same, which
 * is what hides the change of activity (`SPEC.md §8.2`).
 *
 * [hiddenBelow] is how many pixels of the window lie below the screen's edge in the popup.
 *
 * Both are read only while measuring and drawing, so a drag does not recompose.
 */
@Composable
fun PoppyShell(
    session: ReadingSession,
    showCodes: Boolean,
    openness: () -> Float,
    onPage: (AppPage) -> Unit,
    hiddenBelow: () -> Float = { 0f },
    otherPage: @Composable (AppPage) -> Unit = {},
) {
    // Surface sets the text colour along with the background. A plain background
    // leaves text black in the dark theme.
    var navigationHeight by remember { mutableIntStateOf(0) }
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
        Column(Modifier.fillMaxSize()) {
            if (session.page == AppPage.READ) {
                ReadingTop(session, openness)
            }
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                if (session.page == AppPage.READ) {
                    val scroll = rememberScrollState(session.scroll)
                    LaunchedEffect(scroll) { snapshotFlow { scroll.value }.collect { session.scroll = it } }
                    Column(Modifier.fillMaxSize()) {
                        Box(
                            Modifier
                                .weight(1f)
                                .fillMaxWidth()
                                .verticalScroll(scroll),
                        ) {
                            ReadingView(session, showCodes)
                        }
                        // The popup hides the page buttons and more, so the panel moves up to
                        // the edge the reader sees.
                        Box(
                            Modifier.offset {
                                IntOffset(0, -(hiddenBelow().roundToInt() - navigationHeight).coerceAtLeast(0))
                            },
                        ) {
                            SentenceDetails(session, openness)
                        }
                    }
                } else {
                    Column(
                        Modifier
                            .fillMaxSize()
                            .statusBarsPadding()
                            .imePadding()
                            .verticalScroll(rememberScrollState())
                            .padding(20.dp),
                    ) {
                        otherPage(session.page)
                    }
                }
            }
            NavigationBar(
                Modifier.onSizeChanged { navigationHeight = it.height },
                containerColor = MaterialTheme.colorScheme.surfaceVariant,
            ) {
                AppPage.entries.forEach { page ->
                    NavigationBarItem(
                        selected = session.page == page,
                        onClick = { onPage(page) },
                        icon = { Icon(painterResource(page.icon()), contentDescription = null) },
                        label = { Text(page.label) },
                    )
                }
            }
        }
    }
}

private fun AppPage.icon(): Int = when (this) {
    AppPage.READ -> R.drawable.ic_page_read
    AppPage.LANGUAGES -> R.drawable.ic_page_languages
    AppPage.GUIDE -> R.drawable.ic_page_guide
    AppPage.SETTINGS -> R.drawable.ic_page_settings
}

/** Drag handle that turns into the search field as the window opens. */
@Composable
private fun ReadingTop(session: ReadingSession, openness: () -> Float) {
    val statusBar = WindowInsets.statusBars
    Box(
        Modifier
            .fillMaxWidth()
            .layout { measurable, constraints ->
                val full = SearchHeight.roundToPx() + statusBar.getTop(this)
                val height = lerp(HandleHeight.roundToPx(), full, openness())
                val placeable = measurable.measure(Constraints.fixed(constraints.maxWidth, full))
                // Bottom-aligned, so the search field slides in from above.
                layout(constraints.maxWidth, height) { placeable.place(0, height - full) }
            }
            .background(MaterialTheme.colorScheme.surfaceVariant),
    ) {
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .offset(y = (-12).dp)
                .graphicsLayer { alpha = (1f - openness() * 3f).coerceIn(0f, 1f) }
                .size(36.dp, 4.dp)
                .background(MaterialTheme.colorScheme.onSurfaceVariant, CircleShape),
        )
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(SearchHeight)
                .graphicsLayer { alpha = (openness() * 2f - 1f).coerceIn(0f, 1f) }
                .padding(horizontal = 14.dp, vertical = 8.dp),
        ) {
            SearchField(session)
        }
    }
}

@Composable
private fun SearchField(session: ReadingSession) {
    val focus = LocalFocusManager.current

    fun search() {
        val captured = SelectionTrimmer.fromRawSelection(session.query) ?: return
        focus.clearFocus()
        session.lookUp(captured)
    }
    TextField(
        value = session.query,
        onValueChange = { session.query = it },
        placeholder = { Text("Word or sentence") },
        singleLine = true,
        shape = CircleShape,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { search() }),
        trailingIcon = {
            IconButton(onClick = ::search) {
                Icon(painterResource(R.drawable.ic_search), contentDescription = "Look up")
            }
        },
        colors = TextFieldDefaults.colors(
            focusedContainerColor = MaterialTheme.colorScheme.surface,
            unfocusedContainerColor = MaterialTheme.colorScheme.surface,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
        ),
        modifier = Modifier.fillMaxWidth(),
    )
}
