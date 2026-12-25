package com.poppy.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.absolutePadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontSynthesis
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.poppy.ReadingSession
import com.poppy.ReadingTab
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.ClassicalArticle
import com.poppy.bridge.generated.ExampleKind
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.Sarf
import com.poppy.bridge.generated.SarfPerson
import com.poppy.bridge.generated.SentenceAnalysisResponse
import com.poppy.bridge.generated.formLabel
import com.poppy.bridge.generated.partLabel
import com.poppy.bridge.generated.relationLabel
import com.poppy.capture.SelectionTrimmer

/** The reading screen for every language, in the popup and in the app (`SPEC.md §8.3`). */
@Composable
fun ReadingView(session: ReadingSession, showCodes: Boolean, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth()) {
        when (val state = session.state) {
            ReadingState.Empty -> Start(session)
            is ReadingState.Loading -> {
                LinearProgressIndicator(Modifier.fillMaxWidth())
                Message(BiDiFormatting.isolate(state.surface), "Looking it up…")
            }
            is ReadingState.Error -> Message(state.title, state.detail)
            is ReadingState.Loaded -> Loaded(session, state, showCodes)
        }
    }
}

@Composable
private fun Start(session: ReadingSession) {
    Message(
        "Look up a word or a sentence",
        "Type or paste it above. In other apps, select text and tap Poppy.",
    )
    Column(Modifier.padding(horizontal = 20.dp)) {
        Text("Or try one of these", fontWeight = FontWeight.SemiBold)
        LiteraryDemos.all.forEach { demo ->
            Column(
                Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button) {
                        SelectionTrimmer.fromRawSelection(demo.text)?.let(session::lookUp)
                    }
                    .padding(vertical = 10.dp),
            ) {
                InDirectionOf(demo.language) {
                    ScriptText(demo.text, demo.language, 19f, modifier = Modifier.fillMaxWidth())
                }
                Text(demo.author, fontSize = 14.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            HorizontalDivider()
        }
    }
}

@Composable
private fun Message(title: String, detail: String) {
    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, style = MaterialTheme.typography.titleLarge)
        Text(detail, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Loaded(session: ReadingSession, state: ReadingState.Loaded, showCodes: Boolean) {
    val parses = state.response.parses
    val active = parses.getOrNull(state.selectedParseIndex) ?: parses.firstOrNull()
    val language = state.sentence?.dominantLanguage
        ?: active?.language
        ?: state.response.languageCandidates.firstOrNull()?.language
        ?: Language.EN
    val sentence = state.sentence?.takeIf { it.tokens.size > 1 }

    val hasMap = session.tab == ReadingTab.SENTENCE && sentence?.phrases?.isNotEmpty() == true
    if (sentence != null) {
        // The map is the sentence, so it is not written out twice.
        if (!hasMap) SentencePanel(session, state, sentence, language)
        TabRow(session)
    }
    state.sentenceError?.let {
        Text(
            "The sentence couldn’t be analyzed: $it",
            Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    if (sentence != null && hasMap) {
        Column(Modifier.padding(horizontal = 20.dp, vertical = 12.dp)) {
            SentenceMap(sentence, state.arcs, state.selectedTokenIndex, language, session::selectToken)
            val cautions = listOfNotNull(
                LINK_CAUTION + doubtfulLinks(sentence, state.arcs),
                VOWEL_CAUTION.takeIf { sentence.tokens.any { it.vocalization != null } },
            )
            for (caution in cautions) {
                Text(
                    caution,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 16.dp),
                )
            }
        }
    } else if (sentence != null && session.tab == ReadingTab.SENTENCE) {
        SentenceTab(session, state, sentence, language)
    } else if (active == null) {
        Message(
            BiDiFormatting.isolate(state.response.querySurface),
            "Poppy has no entry for this word.",
        )
    } else {
        WordTab(session, state, active, showCodes)
    }
}

/** The selected text, word by word, with the current word's role under it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SentencePanel(
    session: ReadingSession,
    state: ReadingState.Loaded,
    sentence: SentenceAnalysisResponse,
    language: Language,
) {
    val colors = MaterialTheme.colorScheme
    val current = state.arcs.firstOrNull { it.dependentIndex == state.selectedTokenIndex }
    val size = if (sentence.tokens.size > 24) 19f else 23f
    Column(
        Modifier
            .fillMaxWidth()
            .background(colors.surfaceVariant)
            .padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
        InDirectionOf(language) {
            FlowRow(Modifier.fillMaxWidth()) {
                sentence.tokens.forEachIndexed { index, token ->
                    val selected = index == state.selectedTokenIndex
                    val isHead = !selected && current?.isRoot == false && current.headIndex == index
                    val isChild = !selected && state.arcs.any {
                        it.dependentIndex == index && !it.isRoot && it.headIndex == state.selectedTokenIndex
                    }
                    SentenceWord(
                        written(token),
                        language,
                        size,
                        selected,
                        uncertain = hasUncertainVowels(token),
                        link = if (isHead) WordLink.HEAD else if (isChild) WordLink.DEPENDENT else null,
                        modifier = Modifier.selectable(selected, role = Role.Tab) { session.selectToken(index) },
                    )
                }
            }
        }
        Text(
            text = when {
                state.arcs.isEmpty() && language == Language.AR -> AnnotatedString(ARABIC_LINKS_SCOPE)
                state.arcs.isEmpty() ->
                    AnnotatedString("Sentence links are not available for ${BiDiFormatting.languageDisplayName(language)} yet.")
                else -> grammarText(roleLine(current, sentence), language)
            },
            color = colors.primary,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 6.dp),
        )
        if (sentence.tokens.getOrNull(state.selectedTokenIndex)?.let(::hasUncertainVowels) == true) {
            Text(
                UNCERTAIN_VOWELS,
                color = colors.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 6.dp).padding(bottom = 6.dp),
            )
        }
    }
}

/** How a word is linked to the current one: [HEAD] is what it belongs to, [DEPENDENT] belongs to it. */
internal enum class WordLink { HEAD, DEPENDENT }

/** A word of the sentence: filled when current, a solid line under its head, dots under its dependents. */
@Composable
internal fun SentenceWord(
    text: String,
    language: Language,
    size: Float,
    selected: Boolean,
    link: WordLink?,
    modifier: Modifier = Modifier,
    uncertain: Boolean = false,
    doubtfulLink: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    val ink = when {
        selected -> colors.onTertiary
        uncertain -> colors.onSurfaceVariant
        else -> colors.onSurface
    }
    Row(
        Modifier
            .heightIn(min = 44.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(if (selected) colors.tertiary else Color.Transparent)
            .then(modifier)
            .drawBehind { link?.let { linkLine(it, colors.primary, this.size.height - 5.dp.toPx(), 6.dp.toPx()) } }
            .padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ScriptText(
            text,
            language,
            size,
            color = ink,
            modifier = if (uncertain) Modifier.semantics { stateDescription = UNCERTAIN_VOWELS } else Modifier,
        )
        if (doubtfulLink) {
            Text(
                "?",
                fontSize = 14.sp,
                fontWeight = FontWeight.Bold,
                color = ink,
                modifier = Modifier
                    .padding(start = 2.dp, top = 4.dp)
                    .align(Alignment.Top)
                    .semantics { contentDescription = "Uncertain link" },
            )
        }
    }
}

internal fun DrawScope.linkLine(link: WordLink, color: Color, y: Float, inset: Float) = drawLine(
    color = color,
    start = Offset(inset, y),
    end = Offset(size.width - inset, y),
    strokeWidth = 2.dp.toPx(),
    pathEffect = when (link) {
        WordLink.HEAD -> null
        WordLink.DEPENDENT -> PathEffect.dashPathEffect(floatArrayOf(2.dp.toPx(), 3.dp.toPx()))
    },
)

/** The Arabic parser learned from the Quran and leaves other texts alone (`SPEC.md §10`). */
private const val ARABIC_LINKS_SCOPE = "Sentence links for Arabic cover only the Quran so far."

internal fun roleLine(arc: DependencyArc?, sentence: SentenceAnalysisResponse): String = when {
    arc == null -> "This word has no link."
    arc.isRoot -> "Main word of the sentence"
    else -> "${relationLabel(arc.label)} ${BiDiFormatting.isolate(written(sentence.tokens[arc.headIndex]))}"
}

@Composable
private fun TabRow(session: ReadingSession) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
        for ((tab, label) in listOf(ReadingTab.WORD to "Word", ReadingTab.SENTENCE to "Sentence")) {
            val selected = session.tab == tab
            Box(
                Modifier
                    .height(48.dp)
                    .selectable(selected, role = Role.Tab) { session.tab = tab }
                    .drawBehind {
                        if (selected) {
                            val thickness = 3.dp.toPx()
                            drawRect(
                                colors.tertiary,
                                topLeft = Offset(0f, size.height - thickness),
                                size = Size(size.width, thickness),
                            )
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label,
                    fontWeight = FontWeight.SemiBold,
                    color = if (selected) colors.onSurface else colors.onSurfaceVariant,
                )
            }
        }
    }
    HorizontalDivider()
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WordTab(
    session: ReadingSession,
    state: ReadingState.Loaded,
    parse: CandidateParse,
    showCodes: Boolean,
) {
    val colors = MaterialTheme.colorScheme
    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(22.dp)) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                ScriptText(headword(parse), parse.language, 34f, weight = FontWeight.Bold)
                parse.translit?.let {
                    Text(
                        BiDiFormatting.isolate(it),
                        fontFamily = FontFamily.Serif,
                        fontStyle = FontStyle.Italic,
                        fontSize = 18.sp,
                        color = colors.onSurfaceVariant,
                        modifier = Modifier.align(Alignment.CenterVertically),
                    )
                }
            }
            if (parse.gloss.isNotBlank()) {
                Text(BiDiFormatting.isolate(parse.gloss), fontSize = 21.sp, lineHeight = 27.sp)
            }
            Text(
                remember(parse) { formLabel(parse.language, parse.pos, parse.unimorphTags) },
                color = colors.onSurfaceVariant,
            )
            dictionaryForm(parse)?.let {
                Text(withScript("Dictionary form: ", it, parse.language), color = colors.onSurfaceVariant)
            }
        }

        val parts = remember(parse, state.response) { wordParts(parse, state.response.normalizedSurface) }
        if (parts.size > 1 || parse.root != null) {
            Section("How it is built") {
                if (parts.size > 1) {
                    InDirectionOf(parse.language) {
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            parts.forEach { PartCell(it, parse.language) }
                        }
                    }
                }
                parse.root?.let { root ->
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                        Labelled("Root", root, parse.language)
                        parse.pattern?.let { Labelled("Pattern", it, parse.language) }
                    }
                }
            }
        }

        if (parse.language == Language.AR) SarfSection(session, parse)

        val others = remember(parse, state.response) {
            otherReadings(state.response.parses, state.response.parses.indexOf(parse))
        }
        if (others.isNotEmpty()) {
            Section("It could also be") {
                Column { others.forEach { OtherReadingRow(it) { session.selectParse(it.index) } } }
            }
        }

        parse.etymology?.let { etymology ->
            Section("Where it comes from") {
                // Cognates are relatives, not ancestors, so they stay out of the chain.
                val ancestors = etymology.steps.filter { it.rel != "cog" }
                if (ancestors.isNotEmpty()) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        ancestors.forEachIndexed { index, step ->
                            val term = step.term?.let { " ${BiDiFormatting.isolate(it)}" }.orEmpty()
                            Text(if (index == 0) "${step.lang}$term" else "← ${step.lang}$term")
                        }
                    }
                }
                Text(BiDiFormatting.isolate(etymology.summary), color = colors.onSurfaceVariant)
            }
        }

        parse.literaryExamples.firstOrNull()?.let { example ->
            Section(if (example.kind == ExampleKind.USAGE) "In use" else example.kind.name.lowercase().replaceFirstChar(Char::uppercase)) {
                InDirectionOf(parse.language) {
                    Column(Modifier.fillMaxWidth()) {
                        example.text.lines().filter { it.isNotBlank() }.forEach {
                            ScriptText(it, parse.language, 19f)
                        }
                    }
                }
                example.translation?.takeIf { it.isNotBlank() }?.let { Text(it, fontStyle = FontStyle.Italic) }
                example.attribution?.takeIf { it.isNotBlank() }?.let { Text(it, color = colors.onSurfaceVariant) }
            }
        }

        parse.root?.takeIf { parse.language == Language.AR }?.let { ClassicalSection(session, it) }

        Column {
            Box(
                Modifier
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button) { session.showSources = !session.showSources },
                contentAlignment = Alignment.CenterStart,
            ) {
                Text(
                    if (session.showSources) "Hide source" else if (showCodes) "Source and codes" else "Source",
                    color = colors.primary,
                    fontWeight = FontWeight.SemiBold,
                )
            }
            if (session.showSources) {
                Text(evidenceLine(parse))
                parse.notes?.takeIf { it.isNotBlank() }?.let { Text(BiDiFormatting.isolate(it)) }
                if (showCodes && parse.unimorphTags.isNotEmpty()) {
                    Text(
                        parse.unimorphTags.joinToString(" "),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 14.sp,
                        modifier = Modifier.padding(top = 6.dp),
                    )
                }
            }
        }
    }
}

/**
 * Arabic grammar's own account of the word (صرف): what kind of word it is, the forms made from the
 * same verb, and on request all fourteen persons.
 */
@Composable
private fun SarfSection(session: ReadingSession, parse: CandidateParse) {
    val colors = MaterialTheme.colorScheme
    val result by produceState<Result<Sarf?>?>(null, parse) { value = session.sarf(parse) }
    val sarf = result?.getOrNull()
    val error = result?.exceptionOrNull()
    if (sarf == null && error == null) return
    Section("Traditional grammar") {
        if (sarf == null) {
            Text("This couldn’t be opened: ${error?.message ?: error}", color = colors.onSurfaceVariant)
            return@Section
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("How Arabic grammars describe it", color = colors.onSurfaceVariant)
            ArabicTerm("(الصرف)", 15f, colors.onSurfaceVariant)
        }
        sarf.facts.forEach { fact ->
            Column(Modifier.semantics(mergeDescendants = true) {}) {
                Text(fact.label, fontSize = 14.sp, color = colors.onSurfaceVariant)
                ArabicTerm(fact.term, 17f, colors.onSurface)
                if (fact.note.isNotEmpty()) Text(fact.note, color = colors.onSurfaceVariant)
            }
        }
        if (sarf.forms.isNotEmpty()) {
            SelectionContainer {
                Column {
                    sarf.forms.forEach { form ->
                        HorizontalDivider()
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .semantics(mergeDescendants = true) {}
                                .padding(vertical = 6.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text(form.label)
                                ArabicTerm(form.term, 14f, colors.onSurfaceVariant)
                            }
                            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
                                ScriptText(form.form, Language.AR, 21f, weight = FontWeight.Bold)
                            }
                        }
                    }
                    HorizontalDivider()
                }
            }
        }
        if (sarf.persons.isNotEmpty()) SarfPersons(sarf.persons)
    }
}

/** An Arabic grammar term on its own, in the font that stays legible at label size. */
@Composable
private fun ArabicTerm(text: String, size: Float, color: Color) =
    Text(BiDiFormatting.isolate(text), fontFamily = ScriptTypography.grammarTerms, fontSize = size.sp, color = color)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SarfPersons(persons: List<SarfPerson>) {
    val colors = MaterialTheme.colorScheme
    var open by remember(persons) { mutableStateOf(false) }
    Box(
        Modifier
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button) { open = !open }
            .semantics { stateDescription = if (open) "Open" else "Closed" },
        contentAlignment = Alignment.CenterStart,
    ) {
        Text(
            if (open) "Hide all persons" else "Show all persons",
            color = colors.primary,
            fontWeight = FontWeight.SemiBold,
        )
    }
    if (!open) return
    persons.forEach { row ->
        Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(row.person, fontSize = 14.sp, color = colors.onSurfaceVariant)
                ArabicTerm("${row.pronoun} (${row.term})", 14f, colors.onSurfaceVariant)
            }
            InDirectionOf(Language.AR) {
                FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                    listOf(row.past, row.present, row.command).filter { it.isNotEmpty() }.forEach {
                        ScriptText(it, Language.AR, 21f, weight = FontWeight.Bold)
                    }
                }
            }
            HorizontalDivider()
        }
    }
    Text(
        "From the right: past, present and, for “you”, the command.",
        fontSize = 14.sp,
        color = colors.onSurfaceVariant,
    )
}

/** Medieval dictionaries on the word's root. The articles are long, so each opens on tap. */
@Composable
private fun ClassicalSection(session: ReadingSession, root: String) {
    val colors = MaterialTheme.colorScheme
    val result by produceState<Result<List<ClassicalArticle>>?>(null, root) {
        value = session.classicalArticles(root)
    }
    val articles = result?.getOrNull().orEmpty()
    val error = result?.exceptionOrNull()
    if (articles.isEmpty() && error == null) return
    Section("Classical dictionaries") {
        if (error != null) {
            Text("These couldn’t be opened: ${error.message ?: error}", color = colors.onSurfaceVariant)
            return@Section
        }
        Text(withScript("In Arabic, on the root ", root, Language.AR), color = colors.onSurfaceVariant)
        Column {
            articles.forEach { article ->
                val open = session.openArticle == article.title
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clickable(role = Role.Button) { session.openArticle = if (open) null else article.title }
                        .semantics { stateDescription = if (open) "Open" else "Closed" }
                        .heightIn(min = 52.dp)
                        .padding(vertical = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(article.title, color = colors.primary, fontWeight = FontWeight.SemiBold)
                        Text(article.author, fontSize = 14.sp, color = colors.onSurfaceVariant)
                    }
                    Text(if (open) "Hide" else "Read", color = colors.primary)
                }
                if (open) {
                    InDirectionOf(Language.AR) {
                        SelectionContainer {
                            Column(Modifier.fillMaxWidth().padding(bottom = 16.dp)) {
                                article.text.lines().forEach { ScriptText(it, Language.AR, 19f) }
                            }
                        }
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(title, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
        content()
    }
}

@Composable
internal fun PartCell(part: WordPart, language: Language) {
    val colors = MaterialTheme.colorScheme
    val line = when (part.kind) {
        WordPart.Kind.CORE -> colors.tertiary
        WordPart.Kind.AFFIX -> colors.primary
        WordPart.Kind.LINK -> colors.outline
    }
    Column(
        Modifier
            .width(IntrinsicSize.Max)
            .widthIn(min = 60.dp, max = 150.dp)
            .drawBehind { drawRect(line, size = Size(size.width, 3.dp.toPx())) }
            .padding(start = 6.dp, end = 6.dp, top = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        ScriptText(part.text, language, 23f)
        Text(
            remember(part) { partLabel(part.gloss) },
            fontSize = 14.sp,
            lineHeight = 18.sp,
            color = colors.onSurfaceVariant,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
internal fun Labelled(label: String, value: String, language: Language) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant)
        ScriptText(value, language, 20f, weight = FontWeight.Bold)
    }
}

@Composable
private fun OtherReadingRow(other: OtherReading, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .heightIn(min = 52.dp)
            .padding(vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ScriptText(headword(other.parse), other.parse.language, 19f)
        Column(Modifier.weight(1f)) {
            Text(
                BiDiFormatting.isolate(other.parse.gloss),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(other.detail, fontSize = 14.sp, color = colors.onSurfaceVariant)
        }
    }
    HorizontalDivider()
}

/** Every word under the word it belongs to; mirrored for right-to-left languages. */
@Composable
private fun SentenceTab(
    session: ReadingSession,
    state: ReadingState.Loaded,
    sentence: SentenceAnalysisResponse,
    language: Language,
) {
    val colors = MaterialTheme.colorScheme
    val rows = remember(sentence, state.arcs) { sentenceOutline(sentence.tokens.size, state.arcs) }
    Column(Modifier.padding(horizontal = 20.dp, vertical = 12.dp)) {
        InDirectionOf(language) {
            Column {
                rows.forEach { row ->
                    val token = sentence.tokens[row.tokenIndex]
                    val parse = token.parses.firstOrNull()
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .height(IntrinsicSize.Min)
                            .clickable(role = Role.Button) {
                                session.selectToken(row.tokenIndex)
                                session.tab = ReadingTab.WORD
                            }
                            .padding(start = (row.depth.coerceAtMost(6) * 20).dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            Modifier
                                .width(2.dp)
                                .fillMaxHeight()
                                .background(if (row.depth > 0) colors.outline else Color.Transparent),
                        )
                        ScriptText(
                            written(token),
                            language,
                            20f,
                            color = if (row.tokenIndex == state.selectedTokenIndex) colors.tertiary else colors.onSurface,
                        )
                        Column(
                            Modifier
                                .weight(1f)
                                .heightIn(min = 56.dp)
                                .padding(vertical = 6.dp),
                            verticalArrangement = Arrangement.Center,
                        ) {
                            Text(
                                parse?.let { BiDiFormatting.isolate(it.gloss) } ?: "No entry",
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                style = englishStyle(),
                            )
                            val detail = row.arc?.let { roleLine(it, sentence) }
                                ?: parse?.let { formLabel(it.language, it.pos, it.unimorphTags) }
                            detail?.let { Text(grammarText(it, language), fontSize = 14.sp, color = colors.primary, style = englishStyle()) }
                            if (hasUncertainVowels(token)) {
                                Text(UNCERTAIN_VOWELS, fontSize = 14.sp, color = colors.onSurfaceVariant)
                            }
                        }
                    }
                }
            }
        }
        if (sentence.tokens.any { it.vocalization != null }) {
            Text(
                VOWEL_CAUTION,
                color = colors.onSurfaceVariant,
                modifier = Modifier.padding(top = 16.dp),
            )
        }
        if (state.arcs.isNotEmpty()) {
            Text(
                LINK_CAUTION,
                color = colors.onSurfaceVariant,
                modifier = Modifier.padding(top = 16.dp),
            )
        }
    }
}

@Composable
internal fun InDirectionOf(language: Language, content: @Composable () -> Unit) {
    CompositionLocalProvider(
        LocalLayoutDirection provides BiDiFormatting.layoutDirectionFor(language),
        content = content,
    )
}

/** Text in the studied language: right font and line height, isolated from its surroundings. */
@Composable
internal fun ScriptText(
    text: String,
    language: Language,
    size: Float,
    color: Color = MaterialTheme.colorScheme.onSurface,
    weight: FontWeight = FontWeight.Normal,
    modifier: Modifier = Modifier,
) {
    val isolated = if (text.startsWith(BiDiFormatting.FSI)) text else BiDiFormatting.isolate(text)
    val points = size * ScriptTypography.sizeScaleFor(language)
    Text(
        ScriptTypography.spaced(isolated, language),
        modifier.absolutePadding(right = with(LocalDensity.current) { (points * ScriptTypography.strokeRoomFor(language)).sp.toDp() }),
        fontFamily = ScriptTypography.fontFamilyFor(language),
        // Nastaliq fonts have one weight; a simulated bold smears the strokes.
        style = LocalTextStyle.current.copy(fontSynthesis = FontSynthesis.None),
        fontSize = points.sp,
        lineHeight = (points * BiDiFormatting.lineHeightMultiplierFor(language)).sp,
        fontWeight = weight,
        color = color,
    )
}

/** English text keeps its word order inside a right-to-left layout: "Object of نَعْبُدُ". */
@Composable
internal fun englishStyle() = LocalTextStyle.current.copy(textDirection = TextDirection.Ltr)

/**
 * English text on grammar. Arabic terms in brackets, as in `Object (مفعول به)`, take Noto Sans
 * Arabic, which stays legible at label size; words of the sentence keep their own font.
 */
internal fun grammarText(text: String, language: Language): AnnotatedString = buildAnnotatedString {
    text.split(BiDiFormatting.FSI).forEachIndexed { index, piece ->
        val end = piece.indexOf(BiDiFormatting.PDI) + 1
        if (index == 0 || end == 0 || !BiDiFormatting.isRtl(language)) {
            append(if (index == 0) piece else BiDiFormatting.FSI + piece)
        } else {
            val isTerm = toAnnotatedString().text.endsWith("(")
            val font = if (isTerm) ScriptTypography.grammarTerms else ScriptTypography.fontFamilyFor(language)
            withStyle(SpanStyle(fontFamily = font)) { append(BiDiFormatting.FSI + piece.substring(0, end)) }
            append(piece.substring(end))
        }
    }
}

/** English text around one word of the studied language, which keeps its own font. */
internal fun withScript(before: String, word: String, language: Language, after: String = "") = buildAnnotatedString {
    append(before)
    withStyle(
        SpanStyle(
            fontFamily = ScriptTypography.fontFamilyFor(language),
            fontSize = ScriptTypography.sizeScaleFor(language).em,
        ),
    ) { append(ScriptTypography.spaced(BiDiFormatting.isolate(word), language)) }
    append(after)
}
