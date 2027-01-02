package com.poppy.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.poppy.ReadingSession
import com.poppy.bridge.generated.Language
import com.poppy.services.AndroidModelBundle
import com.poppy.services.ByokProvider
import com.poppy.settings.PoppySettings

/** The Settings page: language, readings, Arabic typography (Tashkeel Kitab & Bayan), BYOK, and ONNX models. */
@Composable
fun SettingsContent(
    settings: PoppySettings,
    onUpdateSettings: (PoppySettings) -> Unit,
    onResetDefaults: () -> Unit,
    session: ReadingSession? = null,
    loadApiKey: (ByokProvider) -> String = { "" },
    saveApiKey: (ByokProvider, String) -> Unit = { _, _ -> },
    modifier: Modifier = Modifier,
) {
    var apiKeyText by remember(settings.byokProvider) {
        mutableStateOf(loadApiKey(settings.byokProvider))
    }

    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // 1. Analysis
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
                        text = "Language",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "Auto-detect works from the script and the words around it.",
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
                            Language.AR to "Arabic",
                            Language.FA to "Persian",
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
                        text = "Readings to show per word",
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

        // 2. Display & Arabic Typography (Tashkeel Kitab + Bayan Voice)
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "Display & Arabic Typography",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )

                ToggleSettingRow(
                    title = "Show grammar codes",
                    subtitle = "Adds UniMorph codes such as N MASC SG GEN under Source, for citing.",
                    checked = settings.showUniMorphTags,
                    onCheckedChange = { onUpdateSettings(settings.copy(showUniMorphTags = it)) },
                )

                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))

                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = "Arabic Font",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        ArabicFontChoice.entries.forEach { choice ->
                            FilterChip(
                                selected = settings.arabicFontChoice == choice,
                                onClick = { onUpdateSettings(settings.copy(arabicFontChoice = choice)) },
                                label = { Text(choice.displayName) },
                            )
                        }
                    }

                    if (settings.arabicFontChoice == ArabicFontChoice.TASHKEEL_KITAB) {
                        Text(
                            text = "Tashkeel Mode",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            TashkeelMode.entries.forEach { mode ->
                                FilterChip(
                                    selected = settings.tashkeelMode == mode,
                                    onClick = { onUpdateSettings(settings.copy(tashkeelMode = mode)) },
                                    label = { Text(mode.displayName) },
                                )
                            }
                        }

                        Text(
                            text = "Harakat Palette",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            TashkeelPalette.entries.forEach { pal ->
                                FilterChip(
                                    selected = settings.tashkeelPalette == pal,
                                    onClick = { onUpdateSettings(settings.copy(tashkeelPalette = pal)) },
                                    label = { Text(pal.displayName) },
                                )
                            }
                        }

                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(8.dp))
                                .padding(12.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            InDirectionOf(Language.AR) {
                                ScriptText(
                                    text = "بسم الله الرحمن الرحيم — كتاب الطالب الكبير",
                                    language = Language.AR,
                                    size = 22f,
                                )
                            }
                        }
                    }
                }

                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))

                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = "Bayan Arabic Voice",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf("pm2" to "PM2 (Male MSA)", "sm3" to "SM3 (Female MSA)").forEach { (id, label) ->
                            FilterChip(
                                selected = settings.bayanVoice == id,
                                onClick = { onUpdateSettings(settings.copy(bayanVoice = id)) },
                                label = { Text(label) },
                            )
                        }
                    }
                }
            }
        }

        // 3. AI Context Meaning (BYOK)
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "AI Context Meaning (BYOK)",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Optional: bring your own API key to explain a word’s meaning in context. Keys are encrypted via Android Keystore; Poppy Core stays 100% offline.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    ByokProvider.entries.forEach { provider ->
                        FilterChip(
                            selected = settings.byokProvider == provider,
                            onClick = {
                                val nextModel = if (settings.byokModel in provider.availableModels) {
                                    settings.byokModel
                                } else {
                                    provider.defaultModel
                                }
                                onUpdateSettings(settings.copy(byokProvider = provider, byokModel = nextModel))
                            },
                            label = { Text(provider.displayName) },
                        )
                    }
                }

                val providerModels = settings.byokProvider.availableModels
                val isCustomModel = settings.byokModel !in providerModels
                Text(
                    text = "Model",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    providerModels.forEach { modelId ->
                        FilterChip(
                            selected = settings.byokModel == modelId,
                            onClick = { onUpdateSettings(settings.copy(byokModel = modelId)) },
                            label = { Text(modelId) },
                        )
                    }
                    FilterChip(
                        selected = isCustomModel,
                        onClick = {
                            if (!isCustomModel) {
                                onUpdateSettings(settings.copy(byokModel = ""))
                            }
                        },
                        label = { Text("Custom…") },
                    )
                }

                if (isCustomModel) {
                    OutlinedTextField(
                        value = settings.byokModel,
                        onValueChange = { onUpdateSettings(settings.copy(byokModel = it)) },
                        label = { Text("Custom Model ID") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }

                if (settings.byokProvider == ByokProvider.ON_DEVICE_SLM) {
                    Text(
                        text = "Runs Qwen2.5-1.5B-Instruct 100% offline on-device with no API key. Download the model under On-Device Models below.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    if (settings.byokProvider == ByokProvider.CUSTOM) {
                        OutlinedTextField(
                            value = settings.byokCustomEndpoint,
                            onValueChange = { onUpdateSettings(settings.copy(byokCustomEndpoint = it)) },
                            label = { Text("OpenAI-compatible Endpoint URL") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }

                    OutlinedTextField(
                        value = apiKeyText,
                        onValueChange = {
                            apiKeyText = it
                            saveApiKey(settings.byokProvider, it)
                        },
                        label = { Text("API Key (Android Keystore)") },
                        visualTransformation = PasswordVisualTransformation(),
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }

                ToggleSettingRow(
                    title = "Auto-explain in context on lookup",
                    subtitle = "Calls your configured provider automatically whenever you look up a word.",
                    checked = settings.autoFetchByok,
                    onCheckedChange = { onUpdateSettings(settings.copy(autoFetchByok = it)) },
                )
            }
        }

        // 4. On-Device Models (Bayan 4-ONNX + AraBERTv02 DP)
        if (session != null) {
            Card(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        text = "On-Device Models",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "Optional neural models downloaded on demand and verified by SHA-256. Sentence translation uses Google ML Kit on-device models.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )

                    AndroidModelBundle.entries.forEachIndexed { index, bundle ->
                        val installed = session.isModelInstalled(bundle)
                        val progress = session.modelDownloadStatus[bundle]
                        val err = session.modelDownloadErrors[bundle]

                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                                    Text(
                                        text = bundle.title,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                    Text(
                                        text = bundle.sizeDescription,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                when {
                                    progress != null -> Text(
                                        text = progress,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.primary,
                                    )

                                    installed -> OutlinedButton(onClick = { session.deleteModel(bundle) }) {
                                        Text("Remove")
                                    }

                                    else -> Button(onClick = { session.downloadModel(bundle) }) {
                                        Text("Download")
                                    }
                                }
                            }
                            if (err != null) {
                                Text(
                                    text = err,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.error,
                                )
                            }
                        }
                        if (index < AndroidModelBundle.entries.lastIndex) {
                            HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))
                        }
                    }
                }
            }
        }

        OutlinedButton(
            onClick = onResetDefaults,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Reset settings")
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
