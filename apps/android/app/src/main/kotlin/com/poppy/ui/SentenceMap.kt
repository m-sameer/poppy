package com.poppy.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.ReadingSession
import com.poppy.ReadingTab
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.Phrase
import com.poppy.bridge.generated.PhraseRole
import com.poppy.bridge.generated.SentenceAnalysisResponse
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Who does what: a line per clause, each phrase tinted by its role with the role's name below.
 * The stroke under a phrase differs too, so colour is never the only sign. Curves tie the
 * current word to the word it belongs to and to those that belong to it (`SPEC.md §8.4`).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SentenceMap(
    sentence: SentenceAnalysisResponse,
    arcs: List<DependencyArc>,
    selected: Int,
    language: Language,
    onSelect: (Int) -> Unit,
) {
    val lines = remember(sentence) { clauseLines(sentence.phrases) }
    var map by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val words = remember(sentence) { mutableStateMapOf<Int, Rect>() }
    val color = MaterialTheme.colorScheme.primary
    val place = { index: Int, at: LayoutCoordinates ->
        map?.takeIf { it.isAttached && at.isAttached }?.let { words[index] = it.localBoundingBoxOf(at, false) }
        Unit
    }

    InDirectionOf(language) {
        Column(
            Modifier
                .fillMaxWidth()
                .onGloballyPositioned { map = it }
                .drawWithContent {
                    drawContent()
                    for (arc in arcs) {
                        if (arc.isRoot || (arc.dependentIndex != selected && arc.headIndex != selected)) continue
                        val from = words[arc.dependentIndex] ?: continue
                        val to = words[arc.headIndex] ?: continue
                        val doubtful = sentence.tokens[arc.dependentIndex].syntax?.uncertain == true
                        linkCurve(from, to, arc.dependentIndex == selected, doubtful, color)
                    }
                },
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            lines.forEach { line ->
                Column(Modifier.padding(start = (line.depth.coerceAtMost(3) * 20).dp)) {
                    Text(
                        grammarText(line.caption, language),
                        fontSize = 14.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = englishStyle(),
                    )
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        line.phrases.forEach { PhraseBox(it, sentence, arcs, selected, language, place, onSelect) }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PhraseBox(
    phrase: Phrase,
    sentence: SentenceAnalysisResponse,
    arcs: List<DependencyArc>,
    selected: Int,
    language: Language,
    place: (Int, LayoutCoordinates) -> Unit,
    onSelect: (Int) -> Unit,
) {
    val colors = roleColors(phrase.role)
    // The room on top is for the curves.
    Column(Modifier.padding(top = 22.dp).width(IntrinsicSize.Max)) {
        FlowRow(
            Modifier
                .fillMaxWidth()
                .background(colors.tint, RoundedCornerShape(topStart = 6.dp, topEnd = 6.dp)),
        ) {
            for (index in phrase.firstToken.toInt()..phrase.lastToken.toInt()) {
                val token = sentence.tokens.getOrNull(index) ?: continue
                Box(Modifier.onGloballyPositioned { place(index, it) }) {
                    SentenceWord(
                        written(token) + token.after,
                        language,
                        21f,
                        selected = index == selected,
                        link = linkOf(index, selected, arcs),
                        uncertain = hasUncertainVowels(token),
                        doubtfulLink = token.syntax?.uncertain == true,
                        modifier = Modifier.selectable(index == selected, role = Role.Tab) { onSelect(index) },
                    )
                }
            }
        }
        Box(
            Modifier
                .fillMaxWidth()
                .height(6.dp)
                .drawBehind { roleStroke(phrase.role, colors.ink) },
        )
        Text(
            grammarText(phrase.label, language),
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            color = colors.ink,
            style = englishStyle(),
        )
    }
}

/** How the word at [index] is linked to the current one. */
internal fun linkOf(index: Int, selected: Int, arcs: List<DependencyArc>): WordLink? = when {
    index == selected -> null
    arcs.any { !it.isRoot && it.dependentIndex == selected && it.headIndex == index } -> WordLink.HEAD
    arcs.any { !it.isRoot && it.dependentIndex == index && it.headIndex == selected } -> WordLink.DEPENDENT
    else -> null
}

/** A curve from a word to the one it belongs to, with a dot at the latter. */
private fun DrawScope.linkCurve(from: Rect, to: Rect, strong: Boolean, doubtful: Boolean, color: Color) {
    // Height of a phrase's stroke and name, which a curve to a lower line starts below.
    val label = 34.dp.toPx()
    val bend = 18.dp.toPx()
    var start = Offset(from.center.x, from.top)
    var end = Offset(to.center.x, to.top)
    val startBend: Float
    val endBend: Float
    if (abs(from.top - to.top) < 8.dp.toPx()) {
        startBend = -minOf(24.dp.toPx(), 12.dp.toPx() + abs(from.center.x - to.center.x) * 0.08f)
        endBend = startBend
    } else if (from.top < to.top) {
        start = Offset(from.center.x, from.bottom + label)
        startBend = bend
        endBend = -bend
    } else {
        end = Offset(to.center.x, to.bottom + label)
        startBend = -bend
        endBend = bend
    }
    val path = Path().apply {
        moveTo(start.x, start.y)
        cubicTo(start.x, start.y + startBend, end.x, end.y + endBend, end.x, end.y)
    }
    val dash = if (doubtful) PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 6.dp.toPx())) else null
    val width = if (strong) 3.dp else 1.75.dp
    drawPath(path, color, style = Stroke(width.toPx(), cap = StrokeCap.Round, pathEffect = dash))
    drawCircle(color, 4.dp.toPx(), end)
}

/**
 * Thick for the verb, double for an object, dashes for an indirect one, dots for a
 * circumstance, thin for a connector.
 */
private fun DrawScope.roleStroke(role: PhraseRole, color: Color) {
    fun line(y: Float, width: Float, dash: Pair<Float, Float>? = null, round: Boolean = false) = drawLine(
        color,
        Offset(width.dp.toPx() / 2, y.dp.toPx()),
        Offset(size.width - width.dp.toPx() / 2, y.dp.toPx()),
        strokeWidth = width.dp.toPx(),
        cap = if (round) StrokeCap.Round else StrokeCap.Butt,
        pathEffect = dash?.let { PathEffect.dashPathEffect(floatArrayOf(it.first.dp.toPx(), it.second.dp.toPx())) },
    )
    when (role) {
        PhraseRole.SUBJECT -> line(1.5f, 3f)

        PhraseRole.PREDICATE -> line(3f, 6f)

        PhraseRole.OBJECT -> {
            line(1f, 2f)
            line(5f, 2f)
        }

        PhraseRole.RECIPIENT -> line(1.5f, 3f, dash = 9f to 6f)

        PhraseRole.DETAIL -> line(2f, 3.5f, dash = 0.1f to 7f, round = true)

        PhraseRole.CONNECTOR -> line(0.5f, 1f)
    }
}

/**
 * The current word under the sentence map: what it belongs to and what belongs to it. It sits
 * below the scrolling part, so it stays in view. Empty without a map. The popup ([openness] 0)
 * leaves out the meaning and the source, so the map has room; they grow in as it opens.
 */
@Composable
internal fun SentenceDetails(session: ReadingSession, openness: () -> Float) {
    val state = session.state as? ReadingState.Loaded ?: return
    val sentence = state.sentence?.takeIf { it.phrases.isNotEmpty() } ?: return
    val token = sentence.tokens.getOrNull(state.selectedTokenIndex) ?: return
    if (session.tab != ReadingTab.SENTENCE) return
    val language = sentence.dominantLanguage ?: return
    val colors = MaterialTheme.colorScheme

    Column(Modifier.fillMaxWidth().background(colors.surfaceVariant)) {
        HorizontalDivider()
        Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                ScriptText(written(token), language, 24f, modifier = Modifier.alignByBaseline())
                Text(
                    grammarText(
                        roleLine(state.arcs.firstOrNull { it.dependentIndex == state.selectedTokenIndex }, sentence),
                        language,
                    ),
                    Modifier.alignByBaseline(),
                    color = colors.onSurface,
                )
            }
            token.parses.firstOrNull()?.gloss?.takeIf { it.isNotBlank() }?.let {
                Text(
                    BiDiFormatting.isolate(it),
                    Modifier.growWith(openness).padding(top = 4.dp),
                    color = colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Dependents(session, state, sentence, language)
            if (token.syntax?.uncertain == true) UncertainLink()
            if (hasUncertainVowels(token)) {
                Text(UNCERTAIN_VOWELS, Modifier.padding(top = 8.dp), color = colors.onSurfaceVariant)
            }
            token.syntax?.source?.takeIf { it.isNotEmpty() }?.let { LinkSource(it, Modifier.growWith(openness)) }
        }
        val system = WindowInsets.navigationBars
        Spacer(
            Modifier.layout { measurable, _ ->
                val height = (system.getBottom(this) * (1f - openness())).roundToInt()
                val placeable = measurable.measure(Constraints.fixed(0, height))
                layout(0, height) { placeable.place(0, 0) }
            },
        )
    }
}

/** Takes no space in the popup and all of it in the app. */
private fun Modifier.growWith(openness: () -> Float) = this
    .clipToBounds()
    .layout { measurable, constraints ->
        val placeable = measurable.measure(constraints)
        layout(placeable.width, (placeable.height * openness()).roundToInt()) { placeable.place(0, 0) }
    }

@Composable
private fun Dependents(
    session: ReadingSession,
    state: ReadingState.Loaded,
    sentence: SentenceAnalysisResponse,
    language: Language,
) {
    val colors = MaterialTheme.colorScheme
    val children = state.arcs.filter { !it.isRoot && it.headIndex == state.selectedTokenIndex }
    if (children.isEmpty()) return
    Row(
        Modifier.padding(top = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Belongs to it:", color = colors.onSurfaceVariant)
        Row(
            Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            for (arc in children) {
                val child = sentence.tokens[arc.dependentIndex]
                Row(
                    Modifier
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(colors.surface)
                        .border(1.dp, colors.outlineVariant, RoundedCornerShape(8.dp))
                        .clickable(role = Role.Button) { session.selectToken(arc.dependentIndex) }
                        .padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    ScriptText(written(child), language, 17f, color = colors.primary)
                    Text(
                        grammarText(child.syntax?.shortLabel.orEmpty(), language),
                        fontSize = 14.sp,
                        color = colors.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

@Composable
private fun UncertainLink() {
    val colors = warningColors()
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append("Uncertain link. ") }
            append(UNCERTAIN_LINK)
        },
        Modifier
            .padding(top = 8.dp)
            .background(colors.tint, RoundedCornerShape(8.dp))
            .padding(horizontal = 12.dp, vertical = 8.dp),
        color = colors.ink,
    )
}

@Composable
private fun LinkSource(source: String, modifier: Modifier) {
    val colors = MaterialTheme.colorScheme
    var open by rememberSaveable { mutableStateOf(false) }
    Column(modifier) {
        Box(
            Modifier
                .heightIn(min = 48.dp)
                .clickable(role = Role.Button) { open = !open }
                .semantics { stateDescription = if (open) "Open" else "Closed" },
            contentAlignment = Alignment.CenterStart,
        ) {
            Text(if (open) "▾ Grammar term and source" else "▸ Grammar term and source", color = colors.primary)
        }
        if (open) Text(source, fontSize = 14.sp, lineHeight = 19.sp, color = colors.onSurfaceVariant)
    }
}
