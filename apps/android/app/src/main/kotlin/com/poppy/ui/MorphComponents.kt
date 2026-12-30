package com.poppy.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.formLabel

/**
 * Distinct morphosyntactic segment role mapped to one visual channel
 * (subtle surface tint + micro-label; never color alone, per WCAG 1.4.1 & Bertin).
 */
enum class MorphSegmentRole(val leipzigCode: String, val plainName: String) {
    ROOT("ROOT", "Root + Pattern"),
    STEM("STEM", "Stem"),
    DERIVATIONAL("DERIV", "Derivational"),
    INFLECTIONAL("INFL", "Inflectional"),
    CLITIC("CLITIC", "Clitic"),
    LINK("LINK", "Linking"),
    ;

    val isRootSalient: Boolean
        get() = this == ROOT || this == STEM
}

@Composable
private fun roleSurfaceTint(role: MorphSegmentRole): Color {
    val colors = MaterialTheme.colorScheme
    return when (role) {
        MorphSegmentRole.ROOT -> colors.primary.copy(alpha = 0.11f)
        MorphSegmentRole.STEM -> colors.onSurface.copy(alpha = 0.06f)
        MorphSegmentRole.DERIVATIONAL -> colors.tertiary.copy(alpha = 0.11f)
        MorphSegmentRole.INFLECTIONAL -> colors.secondary.copy(alpha = 0.12f)
        MorphSegmentRole.CLITIC -> warningColors().tint.copy(alpha = 0.75f)
        MorphSegmentRole.LINK -> colors.surfaceVariant.copy(alpha = 0.75f)
    }
}

/**
 * Atomic gloss tag placed directly beneath its target morpheme (Mayer's Spatial Contiguity).
 */
@Composable
fun GlossTag(
    text: String,
    highlighted: Boolean = false,
    compact: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    Text(
        text = text,
        fontSize = if (compact) 11.sp else 12.sp,
        fontFamily = if (compact) FontFamily.Monospace else FontFamily.Default,
        fontWeight = if (highlighted) FontWeight.SemiBold else FontWeight.Normal,
        color = if (highlighted) colors.primary else colors.onSurfaceVariant,
        textAlign = TextAlign.Center,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
    )
}

/**
 * Atomic structured morphosyntactic feature chip bound to `UPOS`, `FEATS`, or `DEPREL`.
 */
@Composable
fun FeatureChip(
    category: String,
    value: String,
    highlighted: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    Surface(
        shape = RoundedCornerShape(6.dp),
        color = if (highlighted) colors.primary.copy(alpha = 0.14f) else colors.surfaceVariant.copy(alpha = 0.7f),
        border = BorderStroke(
            width = if (highlighted) 1.5.dp else 1.dp,
            color = if (highlighted) colors.primary else colors.outlineVariant,
        ),
        modifier = Modifier.semantics(mergeDescendants = true) {
            contentDescription = "$category: $value"
        },
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                category,
                fontSize = 10.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold,
                color = colors.onSurfaceVariant,
            )
            Text(
                value,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = colors.onSurface,
            )
        }
    }
}

/**
 * Compact badge surfacing ambiguity (alternative readings or uncertain vowels/links)
 * without cluttering Tier 1.
 */
@Composable
fun AmbiguityBadge(
    label: String,
    isWarning: Boolean = false,
    onClick: (() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    val warn = warningColors()
    val ink = if (isWarning) warn.ink else colors.primary
    val bg = if (isWarning) warn.tint else colors.primary.copy(alpha = 0.10f)
    val border = if (isWarning) warn.ink.copy(alpha = 0.55f) else colors.primary.copy(alpha = 0.45f)
    val baseMod = if (onClick != null) {
        Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.Button, onClick = onClick)
    } else {
        Modifier
    }
    Surface(
        shape = RoundedCornerShape(6.dp),
        color = bg,
        border = BorderStroke(1.dp, border),
        modifier = baseMod,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                if (isWarning) "!" else "±",
                fontSize = 11.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
                color = ink,
            )
            Text(
                label,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = ink,
            )
        }
    }
}

/**
 * Atomic interactive morpheme segment with:
 * - Bertin visual encoding (tint + micro-label for type, border style for role, bold weight for root salience)
 * - Leipzig boundary markers (`=` clitic, `-` affix)
 * - Non-concatenative Semitic root + pattern overlay slot
 * - Spatial Contiguity (`GlossTag` aligned directly under its morpheme)
 * - WCAG 2.2 focus border (≥3:1) when selected in Tier 2.
 */
@Composable
fun MorphemeSegment(
    part: WordPart,
    language: Language,
    selected: Boolean,
    useLeipzig: Boolean,
    onTap: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val glossText = if (useLeipzig && part.leipzigGloss.isNotBlank()) part.leipzigGloss else part.gloss
    val displaySurface = part.boundaryPrefix + part.text + part.boundarySuffix
    val borderColor = if (selected) colors.primary else colors.outlineVariant
    val bgColor = if (selected) colors.primary.copy(alpha = 0.14f) else roleSurfaceTint(part.role)

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(3.dp),
        modifier = Modifier
            .clip(RoundedCornerShape(8.dp))
            .background(bgColor, RoundedCornerShape(8.dp))
            .drawBehind {
                val strokeWidth = (if (selected) 2.dp else 1.dp).toPx()
                val effect = when (part.role) {
                    MorphSegmentRole.CLITIC -> PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 2.dp.toPx()))
                    MorphSegmentRole.LINK -> PathEffect.dashPathEffect(floatArrayOf(2.dp.toPx(), 2.dp.toPx()))
                    else -> null
                }
                drawRoundRect(
                    color = borderColor,
                    cornerRadius = CornerRadius(8.dp.toPx(), 8.dp.toPx()),
                    style = Stroke(width = strokeWidth, pathEffect = effect),
                )
            }
            .heightIn(min = 44.dp)
            .clickable(role = Role.Button, onClick = onTap)
            .padding(horizontal = 10.dp, vertical = 7.dp)
            .semantics(mergeDescendants = true) {
                contentDescription = "${part.role.plainName} ${part.text}, $glossText"
                if (selected) stateDescription = "Selected"
            },
    ) {
        Text(
            text = (if (useLeipzig) part.role.leipzigCode else part.role.plainName).uppercase(),
            fontSize = 9.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.SemiBold,
            color = if (selected) colors.primary else colors.onSurfaceVariant,
        )

        ScriptText(
            displaySurface,
            language,
            21f,
            weight = if (part.role.isRootSalient) FontWeight.Bold else FontWeight.Medium,
        )

        // Non-concatenative Semitic root + pattern overlay slot
        part.rootOverlay?.let { root ->
            Row(
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .background(colors.onSurface.copy(alpha = 0.06f), RoundedCornerShape(4.dp))
                    .padding(horizontal = 5.dp, vertical = 1.dp),
            ) {
                ScriptText(root, language, 12f, weight = FontWeight.SemiBold)
                part.patternOverlay?.takeIf { it.isNotBlank() }?.let { pat ->
                    Text("·", fontSize = 11.sp, color = colors.onSurfaceVariant)
                    ScriptText(pat, language, 12f)
                }
            }
        }

        if (glossText.isNotBlank()) {
            GlossTag(glossText, highlighted = selected, compact = useLeipzig)
        }
    }
}

/**
 * Tier 1 + Tier 2 `SegmentedWordBar`:
 * Renders morphemes with Leipzig/Plain toggle (Nielsen Heuristic #6) and expands an inline
 * Tier 2 Morpheme Inspector card on tap.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SegmentedWordBar(
    parse: CandidateParse,
    parts: List<WordPart>,
    syntacticRoleLine: String? = null,
    syntacticDeprel: String? = null,
    useLeipzig: Boolean,
    onToggleLeipzig: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val haptic = LocalHapticFeedback.current
    var selectedIndex by remember(parse.lemma, parse.vocalized) { mutableStateOf<Int?>(null) }

    Column(
        modifier = Modifier.animateContentSize(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "How it is built",
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Spacer(Modifier.weight(1f))
            Surface(
                shape = RoundedCornerShape(6.dp),
                color = colors.primary.copy(alpha = 0.10f),
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(role = Role.Button) {
                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        onToggleLeipzig()
                    },
            ) {
                Text(
                    if (useLeipzig) "Leipzig / UD" else "Plain labels",
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.primary,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                )
            }
        }

        if (parts.isNotEmpty()) {
            InDirectionOf(parse.language) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    parts.forEachIndexed { idx, part ->
                        MorphemeSegment(
                            part = part,
                            language = parse.language,
                            selected = selectedIndex == idx,
                            useLeipzig = useLeipzig,
                            onTap = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                selectedIndex = if (selectedIndex == idx) null else idx
                            },
                        )
                    }
                }
            }
        }

        // Tier 2: Inline Morpheme Inspector Card
        val sel = selectedIndex?.let { parts.getOrNull(it) }
        if (sel != null) {
            Surface(
                shape = RoundedCornerShape(8.dp),
                color = colors.primary.copy(alpha = 0.06f),
                border = BorderStroke(1.5.dp, colors.primary.copy(alpha = 0.45f)),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        ScriptText(
                            sel.boundaryPrefix + sel.text + sel.boundarySuffix,
                            parse.language,
                            18f,
                            weight = FontWeight.Bold,
                        )
                        Text("→", color = colors.onSurfaceVariant)
                        Text(
                            if (useLeipzig && sel.leipzigGloss.isNotBlank()) sel.leipzigGloss else sel.gloss,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = colors.primary,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            "✕",
                            fontSize = 14.sp,
                            color = colors.onSurfaceVariant,
                            modifier = Modifier
                                .clickable(role = Role.Button) { selectedIndex = null }
                                .padding(4.dp),
                        )
                    }

                    if (sel.functionNote.isNotBlank()) {
                        Text(sel.functionNote, fontSize = 13.sp, color = colors.onSurface)
                    }

                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        FeatureChip(
                            "ROLE",
                            if (useLeipzig) sel.role.leipzigCode else sel.role.plainName,
                            highlighted = true,
                        )
                        FeatureChip(
                            "UPOS",
                            if (useLeipzig) {
                                parse.pos.name
                            } else {
                                remember(parse) { formLabel(parse.language, parse.pos, parse.unimorphTags) }
                            },
                        )
                        syntacticDeprel?.takeIf { it.isNotBlank() }?.let {
                            FeatureChip("DEPREL", it, highlighted = true)
                        }
                        if (useLeipzig && parse.unimorphTags.isNotEmpty()) {
                            FeatureChip("FEATS", parse.unimorphTags.joinToString("."))
                        }
                    }

                    syntacticRoleLine?.takeIf { it.isNotBlank() }?.let {
                        Text(it, fontSize = 12.sp, color = colors.primary)
                    }
                }
            }
        } else if (parts.size > 1) {
            Text(
                "Tap any segment to inspect its grammatical role and features.",
                fontSize = 12.sp,
                color = colors.onSurfaceVariant,
            )
        }
    }
}

/**
 * Tier 3 `MorphInspectorDrawer`:
 * Collapsible disclosure panel for full inflection paradigms (`Sarf`), etymology,
 * literary examples, classical dictionaries, alternative parses, and source/codes.
 */
@Composable
fun MorphInspectorDrawer(
    title: String,
    summary: String? = null,
    expanded: Boolean,
    onToggle: () -> Unit,
    content: @Composable () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Column(
        modifier = Modifier.animateContentSize(),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Surface(
            shape = RoundedCornerShape(8.dp),
            color = colors.onSurface.copy(alpha = 0.04f),
            border = BorderStroke(1.dp, colors.outlineVariant),
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(8.dp))
                .clickable(role = Role.Button, onClick = onToggle)
                .semantics { stateDescription = if (expanded) "Expanded" else "Collapsed" },
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    if (expanded) "▾" else "▸",
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Bold,
                    color = colors.primary,
                )
                Text(title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = colors.onSurface)
                if (!summary.isNullOrBlank() && !expanded) {
                    Text(
                        "· $summary",
                        fontSize = 13.sp,
                        color = colors.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        AnimatedVisibility(
            visible = expanded,
            enter = fadeIn() + expandVertically(),
            exit = fadeOut() + shrinkVertically(),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
                content()
            }
        }
    }
}
