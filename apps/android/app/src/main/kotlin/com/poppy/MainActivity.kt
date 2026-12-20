package com.poppy

import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.poppy.bridge.generated.MorphException
import com.poppy.bridge.generated.PackInfo
import com.poppy.storage.PackStorageException
import com.poppy.ui.BiDiFormatting
import com.poppy.ui.MorphAnalysisContent
import com.poppy.ui.MorphLookupUiState
import com.poppy.ui.PoppyTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale

/**
 * Launcher companion activity for managing offline language packs, viewing dataset licenses,
 * importing `.zip` / `.poppypack` archives, and testing offline morphological lookups.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val app = application as PoppyApplication

        setContent {
            PoppyTheme {
                PoppyHomeScreen(
                    app = app,
                    openInputStream = { uri -> contentResolver.openInputStream(uri) },
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PoppyHomeScreen(
    app: PoppyApplication,
    openInputStream: (Uri) -> java.io.InputStream?,
) {
    val scope = rememberCoroutineScope()
    var packs by remember { mutableStateOf<List<PackInfo>>(emptyList()) }
    var statusMessage by remember { mutableStateOf<String?>(null) }
    var queryText by remember { mutableStateOf("") }
    var lookupState by remember { mutableStateOf<MorphLookupUiState?>(null) }

    fun refreshPacks() {
        scope.launch {
            try {
                val engine = app.getOrOpenEngine()
                packs = withContext(Dispatchers.IO) { engine.loadedPacks() }
                statusMessage = null
            } catch (e: MorphException.PackNotFound) {
                packs = emptyList()
                statusMessage = "No language packs installed yet. Import a .poppypack or .zip pack below."
            } catch (e: Exception) {
                packs = emptyList()
                statusMessage = e.message ?: "Failed to load language packs."
            }
        }
    }

    LaunchedEffect(Unit) {
        refreshPacks()
    }

    val importLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            try {
                val imported = withContext(Dispatchers.IO) {
                    val stream = openInputStream(uri)
                        ?: throw PackStorageException("Could not open selected archive.")
                    stream.use { app.packStorage.importPackArchive(it) }
                }
                val engine = app.reloadEngine()
                packs = withContext(Dispatchers.IO) { engine.loadedPacks() }
                statusMessage = "Imported: ${imported.joinToString(", ")}"
            } catch (e: Exception) {
                statusMessage = "Import failed: ${e.message ?: e::class.java.simpleName}"
            }
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Text(
                        text = "Poppy",
                        fontWeight = FontWeight.Bold,
                    )
                },
            )
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Card(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = "System Text Selection",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "Select any word in Chrome, Notes, PDF readers, or messaging apps and tap \"Poppy\" in the selection toolbar to inspect its offline morphological breakdown.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            // Installed packs section
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "Offline Language Packs (${packs.size})",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    OutlinedButton(
                        onClick = {
                            importLauncher.launch(arrayOf("application/zip", "application/octet-stream", "*/*"))
                        },
                    ) {
                        Text("Import Pack")
                    }
                }

                statusMessage?.let { msg ->
                    Text(
                        text = msg,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }

                packs.forEach { pack ->
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        tonalElevation = 1.dp,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(
                            modifier = Modifier.padding(12.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(
                                    text = "${BiDiFormatting.languageDisplayName(pack.language)} (${BiDiFormatting.languageBadgeCode(pack.language)})",
                                    style = MaterialTheme.typography.titleSmall,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Text(
                                    text = formatBytes(pack.sizeBytes),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            Text(
                                text = "v${pack.packVersion} • schema ${pack.schemaVersion}",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(
                                text = pack.licensesSummary,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }

            // Quick offline test lookup
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Test Offline Lookup",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = queryText,
                        onValueChange = { queryText = it },
                        placeholder = { Text("e.g. Arbeitsvertragsrecht or وبكتابهم") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        enabled = queryText.isNotBlank(),
                        onClick = {
                            val token = queryText.trim()
                            lookupState = MorphLookupUiState.Loading(token)
                            scope.launch {
                                lookupState = try {
                                    val engine = app.getOrOpenEngine()
                                    val response = withContext(Dispatchers.Default) {
                                        engine.analyze(token, null, 5u)
                                    }
                                    MorphLookupUiState.Loaded(response, 0)
                                } catch (e: Exception) {
                                    MorphLookupUiState.Error(
                                        title = "Lookup failed",
                                        detail = e.message ?: e::class.java.simpleName,
                                    )
                                }
                            }
                        },
                    ) {
                        Text("Analyze")
                    }
                }

                lookupState?.let { current ->
                    Spacer(modifier = Modifier.height(4.dp))
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        tonalElevation = 2.dp,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        MorphAnalysisContent(
                            state = current,
                            onSelectParse = { idx ->
                                val s = lookupState
                                if (s is MorphLookupUiState.Loaded) {
                                    lookupState = s.copy(selectedParseIndex = idx)
                                }
                            },
                            modifier = Modifier.padding(16.dp),
                        )
                    }
                }
            }
        }
    }
}

private fun formatBytes(sizeBytes: ULong): String {
    val mb = sizeBytes.toDouble() / (1024.0 * 1024.0)
    return String.format(Locale.US, "%.1f MB", mb)
}
