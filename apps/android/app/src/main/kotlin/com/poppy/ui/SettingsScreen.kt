package com.poppy.ui

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.poppy.bridge.generated.Language
import com.poppy.settings.PoppySettings
import kotlin.math.roundToInt

/**
 * Settings screen for controlling Android popup appearance timing, default language,
 * parse count, and beginner-friendly display toggles.
 */
@Composable
fun SettingsContent(
    settings: PoppySettings,
    onUpdateSettings: (PoppySettings) -> Unit,
    onResetDefaults: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // 1. Popup window timing
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "Popup Window Delay",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = if (settings.popupDelayMs == 0) "Instant" else "${settings.popupDelayMs} ms",
                        style = MaterialTheme.typography.labelLarge,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }

                Text(
                    text = "Controls how soon Poppy's bottom sheet appears after you tap \"Poppy\" in Android's text-selection menu. Analysis runs in the background while waiting.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )

                Slider(
                    value = settings.popupDelayMs.toFloat(),
                    onValueChange = { raw ->
                        val snapped = ((raw / 50f).roundToInt() * 50)
                            .coerceIn(PoppySettings.MIN_POPUP_DELAY_MS, PoppySettings.MAX_POPUP_DELAY_MS)
                        onUpdateSettings(settings.copy(popupDelayMs = snapped))
                    },
                    valueRange = PoppySettings.MIN_POPUP_DELAY_MS.toFloat()..PoppySettings.MAX_POPUP_DELAY_MS.toFloat(),
                    steps = 19,
                )

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    listOf(0 to "Instant", 150 to "150 ms", 300 to "300 ms", 500 to "500 ms", 800 to "800 ms")
                        .forEach { (ms, label) ->
                            FilterChip(
                                selected = settings.popupDelayMs == ms,
                                onClick = { onUpdateSettings(settings.copy(popupDelayMs = ms)) },
                                label = { Text(label) },
                            )
                        }
                }
            }
        }

        // 2. Analysis preferences
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "Analysis",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )

                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = "Default Language",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "Leave on Auto-detect for automatic script and context recognition, or pin a specific language.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        val options: List<Pair<Language?, String>> = listOf(
                            null to "Auto-detect",
                            Language.DE to "German",
                            Language.EN to "English",
                            Language.AR to "Arabic",
                            Language.FA to "Persian",
                            Language.UR to "Urdu",
                            Language.HE to "Hebrew",
                            Language.HI to "Hindi",
                            Language.AZ to "Azerbaijani",
                            Language.SD to "Sindhi",
                            Language.PA to "Punjabi",
                            Language.BN to "Bengali",
                            Language.TR to "Turkish",
                        )
                        options.forEach { (lang, label) ->
                            FilterChip(
                                selected = settings.defaultLanguage == lang,
                                onClick = { onUpdateSettings(settings.copy(defaultLanguage = lang)) },
                                label = { Text(label) },
                            )
                        }
                    }
                }

                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))

                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = "Maximum Ranked Parses",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        listOf(3, 5, 8, 10).forEach { count ->
                            FilterChip(
                                selected = settings.maxParses == count,
                                onClick = { onUpdateSettings(settings.copy(maxParses = count)) },
                                label = { Text("$count") },
                            )
                        }
                    }
                }
            }
        }

        // 3. Display preferences
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Display",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )

                ToggleSettingRow(
                    title = "Show Grammar Tags (UniMorph)",
                    subtitle = "Turn off for a simpler view without technical tags like N;MASC;SG;GEN.",
                    checked = settings.showUniMorphTags,
                    onCheckedChange = { onUpdateSettings(settings.copy(showUniMorphTags = it)) },
                )

                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))

                ToggleSettingRow(
                    title = "Show Lookup Speed",
                    subtitle = "Display the offline engine timing badge (e.g., 42 µs) in the popup header.",
                    checked = settings.showLatency,
                    onCheckedChange = { onUpdateSettings(settings.copy(showLatency = it)) },
                )
            }
        }

        OutlinedButton(
            onClick = onResetDefaults,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Reset Settings to Defaults")
        }
    }
}

@Composable
private fun ToggleSettingRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
        )
    }
}
